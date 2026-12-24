//! The widget types of the client, with the methods and script handlers of each.
//!
//! The documentation describes script objects, but does not say which widget has
//! which of them. This section of the manifest comes from an observed client.

use super::{ApiManifest, FunctionDoc, active};
use serde::Deserialize;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::OnceLock;

/// What a widget type adds to the types it inherits from.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct WidgetDoc {
    /// What `GetObjectType` returns, if that is not the name of the type.
    #[serde(rename = "objectType")]
    pub object_type: Option<String>,
    /// No object has exactly this type.
    #[serde(rename = "virtual")]
    pub is_virtual: bool,
    pub inherits: Vec<String>,
    pub methods: Vec<String>,
    pub scripts: Vec<String>,
}

/// A widget type with everything that it inherits.
#[derive(Debug)]
pub struct ClientWidget {
    pub name: &'static str,
    /// What `GetObjectType` returns.
    pub object_type: &'static str,
    /// Each method with the type that declares it.
    pub methods: HashMap<&'static str, &'static str>,
    /// Script handlers by their name in lower case.
    scripts: HashMap<String, &'static str>,
    /// Names for which `IsObjectType` returns true, in lower case.
    is_a: HashSet<String>,
}

impl ClientWidget {
    fn new(name: &'static str, object_type: &'static str) -> Self {
        Self {
            name,
            object_type,
            methods: HashMap::new(),
            scripts: HashMap::new(),
            is_a: HashSet::new(),
        }
    }

    /// Add what `name` declares and inherits. The most derived declaration wins.
    fn inherit(&mut self, types: &'static BTreeMap<String, WidgetDoc>, name: &'static str) {
        let Some(doc) = types.get(name) else {
            return;
        };
        for method in &doc.methods {
            self.methods.entry(method).or_insert(name);
        }
        for script in &doc.scripts {
            self.scripts.insert(script.to_ascii_lowercase(), script);
        }
        if !doc.is_virtual || doc.object_type.is_some() {
            let object_type = doc.object_type.as_deref().unwrap_or(name);
            self.is_a.insert(object_type.to_ascii_lowercase());
        }
        for parent in &doc.inherits {
            self.inherit(types, parent);
        }
    }

    pub fn is_a(&self, object_type: &str) -> bool {
        self.is_a.contains(&object_type.to_ascii_lowercase())
    }

    /// The name of a script handler as the client spells it. `None`: this type lacks it.
    pub fn script(&self, handler: &str) -> Option<&'static str> {
        self.scripts.get(&handler.to_ascii_lowercase()).copied()
    }

    /// The documentation of a method. Of the script objects that document this name,
    /// the one that shares most of its methods with this type describes it.
    pub fn documentation(&self, method: &str) -> Option<&'static FunctionDoc> {
        let shared = |object: &BTreeMap<String, FunctionDoc>| {
            let count = object.keys().filter(|name| self.methods.contains_key(name.as_str()));
            count.count() as f64 / object.len() as f64
        };
        active()?
            .methods
            .values()
            .filter_map(|object| Some((shared(object), object.get(method)?)))
            .max_by(|(left, _), (right, _)| left.total_cmp(right))
            .map(|(_, function)| function)
    }
}

fn flatten(manifest: &'static ApiManifest) -> HashMap<String, ClientWidget> {
    let mut widgets = HashMap::new();
    for (name, doc) in &manifest.widgets {
        let mut widget = ClientWidget::new(name, doc.object_type.as_deref().unwrap_or(name));
        widget.inherit(&manifest.widgets, name);
        widgets.insert(name.to_ascii_lowercase(), widget);
    }
    widgets
}

/// The type with this name in `CreateFrame`, `CreateAnimation` or `GetObjectType`,
/// case-insensitive. `None`: the client has no such type, or the manifest cannot tell.
pub fn widget(name: &str) -> Option<&'static ClientWidget> {
    static WIDGETS: OnceLock<HashMap<String, ClientWidget>> = OnceLock::new();
    let manifest = active()?;
    let widgets = WIDGETS.get_or_init(|| flatten(manifest));
    widgets.get(&name.to_ascii_lowercase()).or_else(|| {
        widgets
            .values()
            .find(|widget| widget.object_type.eq_ignore_ascii_case(name))
    })
}
