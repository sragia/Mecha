//! The binding file of an addon: the commands that it declares and the code that they run.
//!
//! Measured by wowless in 12.2.0.71569: the client loads the file after the other files of
//! the addon and before its saved variables, skips debug bindings, and keeps the first
//! declaration of a command. A command whose body does not compile stays in the list.

use super::LoadResult;
use super::addon::AddonContext;
use super::error::LoadError;
use super::lua_file::{compile_from_source, run_addon_chunk};
use super::xml_file::load_xml_file;
use crate::lua_api::LoaderEnv;
use crate::lua_api::globals::enum_data::CUSTOM_BINDING_TYPE;
use crate::lua_api::globals::keybindings::bindings_changed;
use crate::lua_api::methods::{registry_table_or_create, table_set};
use crate::lua_api::sim_substates::{
    BINDING_CONTEXTS, BindingBody, BindingCommand, BindingRow, NO_CONTEXT,
};
use crate::toc::TocFile;
use crate::xml::BindingXml;
use rilua::Val;
use std::path::PathBuf;

/// Load the binding file of an addon, if it has one.
pub(super) fn load(
    env: &LoaderEnv<'_>,
    toc: &TocFile,
    ctx: &AddonContext<'_>,
    result: &mut LoadResult,
) {
    let Some(path) = path_in(toc) else {
        return;
    };
    // An addon can also name the file among its other files.
    if !toc.file_paths().contains(&path) {
        let loaded = load_xml_file(env, &path, ctx, &mut result.timing, &mut result.warnings);
        if let Err(error) = loaded {
            result.warnings.push(format!("{}: {error}", path.display()));
        }
    }
    mark_addon(env, ctx.name);
    if let Err(error) = env.with_state(bindings_changed) {
        result.warnings.push(format!("{}: {error}", path.display()));
    }
}

/// The file that the TOC names, or `Bindings.xml`, whose name can have the same suffixes as
/// that of the TOC.
fn path_in(toc: &TocFile) -> Option<PathBuf> {
    if let Some(path) = toc.bindings_file() {
        return path.is_file().then_some(path);
    }
    let files: Vec<PathBuf> = std::fs::read_dir(&toc.addon_dir)
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .collect();
    super::active_profile_toc_suffixes()
        .iter()
        .find_map(|suffix| {
            let wanted = format!("Bindings{suffix}.xml");
            let file = files.iter().find(|path| {
                let name = path.file_name().and_then(|name| name.to_str());
                name.is_some_and(|name| name.eq_ignore_ascii_case(&wanted))
            });
            file.cloned()
        })
}

fn mark_addon(env: &LoaderEnv<'_>, name: &str) {
    let mut state = env.state().borrow_mut();
    let addon = (state.addons.iter_mut()).find(|addon| addon.folder_name == name);
    if let Some(addon) = addon {
        addon.contains_bindings = true;
    }
}

/// Add a command to the key bindings. `file` is the path that messages name.
pub(super) fn declare(
    env: &LoaderEnv<'_>,
    binding: &BindingXml,
    file: &str,
    ctx: &AddonContext<'_>,
) {
    let Some(name) = &binding.name else {
        return;
    };
    if binding.debug {
        return;
    }
    if env.state().borrow().keybindings.command(name).is_some() {
        env.state().borrow_mut().queue_warning(format!(
            "Binding {name} was attempted to be loaded more than once. Source: {file}"
        ));
        return;
    }
    let body = binding.body.as_deref().map_or("", str::trim_start);
    let function = (!body.is_empty()).then(|| compile_body(env, name, body, ctx));
    let mut state = env.state().borrow_mut();
    let bindings = &mut state.keybindings;
    // The error is with the error handler already.
    if let Some(Ok(function)) = function {
        let run_on_up = binding.run_on_up;
        let body = BindingBody {
            function,
            run_on_up,
        };
        bindings.bodies.insert(name.clone(), body);
    }
    bindings.declare(name, command(binding));
    if let Some(key) = &binding.default {
        bindings.suggest_key(key, name);
    }
    bindings.declared_rows.extend(rows(binding, name));
}

/// The body becomes a function of the key state. Its chunk has the name of the command, and
/// its lines count from the first text of the body.
fn compile_body(
    env: &LoaderEnv<'_>,
    name: &str,
    body: &str,
    ctx: &AddonContext<'_>,
) -> Result<Val, LoadError> {
    let source = format!("return function(keystate) {body} end");
    env.with_state(|state| {
        let chunk = compile_from_source(state, source.as_bytes(), name)?;
        let roots = registry_table_or_create(state, "__binding_body_roots");
        let function = run_addon_chunk(state, chunk, ctx, name, false)?;
        table_set(state, roots, name, function);
        Ok(function)
    })
}

fn command(binding: &BindingXml) -> BindingCommand {
    let position = |names: &[&str], wanted: &Option<String>| {
        let wanted = wanted.as_deref()?;
        let index = names.iter().position(|name| *name == wanted)?;
        i32::try_from(index).ok()
    };
    let tags = binding.search_tags.as_deref().unwrap_or_default();
    BindingCommand {
        context: position(&BINDING_CONTEXTS, &binding.binding_context).unwrap_or(NO_CONTEXT),
        search_tags: (tags.split(',').map(str::trim))
            .filter(|tag| !tag.is_empty())
            .map(str::to_string)
            .collect(),
        custom_type: position(CUSTOM_BINDING_TYPE.1, &binding.custom_binding_id),
    }
}

/// Rows of the key binding panel. A header row has the name `HEADER_<header>`
/// (Blizzard_BindingUI.lua:87; measured by wowless). INFERRED: a preface row follows the
/// header, named as its global string, and hidden and platform rows are not in the list.
fn rows(binding: &BindingXml, name: &str) -> Vec<BindingRow> {
    if binding.hidden || binding.platform.is_some() {
        return Vec::new();
    }
    let header = (binding.header.iter()).map(|header| format!("HEADER_{header}"));
    let preface = (binding.preface.iter()).map(|preface| format!("PREFACE_{preface}"));
    let names = header.chain(preface).chain([name.to_string()]);
    let rows = names.map(|name| BindingRow {
        name,
        category: binding.category.clone(),
    });
    rows.collect()
}
