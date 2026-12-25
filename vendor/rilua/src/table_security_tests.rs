use super::*;
use crate::LuaApi;

#[test]
fn secret_payload_kind_covers_tags_and_contents_flag_without_unwrap() -> LuaResult<()> {
    let mut state = LuaState::new();
    let table = state.gc.alloc_table(Table::new());
    let text = state.gc.intern_string(b"payload");
    let function = state.gc.alloc_closure(crate::vm::closure::Closure::Rust(
        crate::vm::closure::RustClosure::new(|_| Ok(0), "kind_test"),
    ));
    let userdata = state.gc.alloc_userdata(Userdata::new(Box::new(17_u32)));
    let thread = state.gc.alloc_thread(crate::vm::state::LuaThread::new(
        Val::Function(function),
        state.global,
    ));
    let values = [
        (Val::Nil, SecretPayloadKind::Nil),
        (Val::Bool(false), SecretPayloadKind::Boolean),
        (Val::Num(3.0), SecretPayloadKind::Number),
        (Val::Str(text), SecretPayloadKind::String),
        (Val::Table(table), SecretPayloadKind::Table),
        (Val::LightUserdata(4), SecretPayloadKind::LightUserdata),
        (Val::Function(function), SecretPayloadKind::Function),
        (Val::Userdata(userdata), SecretPayloadKind::Userdata),
        (Val::Thread(thread), SecretPayloadKind::Thread),
    ];
    for (value, kind) in values {
        let wrapped = wrap_secret(&mut state, value)?;
        assert_eq!(secret_payload_kind(&state, wrapped), Some(kind));
        assert!(is_secret_value(&state, wrapped));
        assert_eq!(
            is_secret_table(&state, wrapped),
            kind == SecretPayloadKind::Table
        );
        assert_eq!(secret_payload_kind(&state, value), None);
    }
    assert!(!is_secret_table(&state, Val::Table(table)));
    set_table_security(&mut state, table, 2)?;
    assert!(is_secret_table(&state, Val::Table(table)));
    state.call_stack[0].taint = Some("Addon".to_owned());
    assert!(is_secret_table(&state, Val::Table(table)));
    assert!(set_table_security(&mut state, table, 2).is_ok());
    Ok(())
}

#[test]
fn secret_access_revocation_tracks_frames_without_changing_taint() -> LuaResult<()> {
    use crate::vm::callinfo::CallInfo;
    let mut state = LuaState::new();
    let secret = wrap_host_secret_number(&mut state, 7.0);
    state.push(secret);
    assert!(revoke_secret_access(&mut state).is_err());
    let mut frame = CallInfo::new(0, 1, 20, 0);
    frame.is_lua = true;
    state.push_ci(frame);
    revoke_secret_access(&mut state)?;
    assert!(state_is_secure(&state));
    assert!(!can_access_secrets(&state));
    assert!(unwrap_secret(&state, secret).is_err());
    state.push_ci(CallInfo::new(0, 1, 20, 0));
    assert!(!can_access_secrets(&state));
    state.pop_ci();
    assert!(!can_access_secrets(&state));
    state.pop_ci();
    assert!(can_access_secrets(&state));
    assert_eq!(unwrap_secret(&state, secret)?, Val::Num(7.0));
    Ok(())
}

#[test]
fn secret_transform_binary_payload_errors_and_kind_validation() -> LuaResult<()> {
    let mut state = LuaState::new();
    let bytes = state.gc.intern_string(&[0, 255, b'A']);
    let input = wrap_secret(&mut state, Val::Str(bytes))?;
    state.push(input);
    let output = transform_host_secret_string(&mut state, input, |bytes| {
        Ok(bytes.iter().rev().copied().collect())
    })?;
    state.push(output);
    let Val::Str(result) = unwrap_secret(&state, output)? else {
        return Err(runtime_error("string expected"));
    };
    assert_eq!(
        state
            .gc
            .string_arena
            .get(result)
            .map(crate::vm::string::LuaString::data),
        Some([b'A', 255, 0].as_slice())
    );
    assert!(
        transform_host_secret_string(&mut state, input, |_| Err(runtime_error("host failure")))
            .is_err()
    );
    assert_eq!(unwrap_secret(&state, input)?, Val::Str(bytes));
    let number = wrap_host_secret_number(&mut state, 3.0);
    assert!(transform_host_secret_string(&mut state, number, |_| Ok(vec![])).is_err());
    Ok(())
}

fn host_number_inspector_lua() -> LuaResult<Lua> {
    let mut lua = Lua::new()?;
    register_table_security(&mut lua)?;
    lua.register_function("inspect_number", inspect_restricted_host_number)?;
    lua.register_function("drop_number_access", |state| {
        revoke_secret_access(state)?;
        Ok(0)
    })?;
    let secret = wrap_host_secret_number(lua.state_mut(), 42.0);
    lua.state_mut().push(secret);
    lua.set_global_val("HostNumber", secret)?;
    lua.state_mut().pop();
    lua.exec("debug.settaintmode(true)")?;
    Ok(lua)
}

#[derive(Debug, PartialEq, Eq)]
enum InspectedNumberSelector {
    Fixture,
}

fn snapshot_number_inspector_taints(state: &LuaState) -> Vec<Option<String>> {
    state.call_stack[..=state.ci]
        .iter()
        .map(|frame| frame.taint.clone())
        .collect()
}

fn inspect_restricted_host_number(state: &mut LuaState) -> LuaResult<u32> {
    let input = state.stack_get(state.base);
    let taints_before = snapshot_number_inspector_taints(state);
    let secure_before = state_is_secure(state);
    assert!(!can_access_secrets(state));
    let denial = unwrap_secret(state, input).unwrap_err();
    assert!(
        denial
            .to_string()
            .contains("secret access requires an untainted caller without revoked access")
    );
    let selector = inspect_host_secret_number(state, input, |number| {
        assert_eq!(number, 42.0);
        Ok(InspectedNumberSelector::Fixture)
    })?;
    assert_eq!(selector, InspectedNumberSelector::Fixture);
    let taints_after = snapshot_number_inspector_taints(state);
    assert_eq!(taints_after, taints_before);
    assert_eq!(state_is_secure(state), secure_before);
    assert!(!can_access_secrets(state));
    assert!(unwrap_secret(state, input).is_err());
    // No payload or host selector is pushed back to Lua.
    Ok(0)
}

#[test]
fn host_secret_number_inspector_accepts_tainted_host_callback_without_unwrap() -> LuaResult<()> {
    let mut lua = host_number_inspector_lua()?;
    lua.exec(
        r"
        local function addon()
            assert(debug.getstacktaint() == 'NumberAddon')
            assert(select('#', inspect_number(HostNumber)) == 0)
            assert(debug.getstacktaint() == 'NumberAddon')
            assert(not pcall(secretunwrap, HostNumber))
        end
        debug.setobjecttaint(addon, 'NumberAddon')
        addon()
        assert(debug.getstacktaint() == nil)
        assert(secretunwrap(HostNumber) == 42)
    ",
    )?;
    let secret = lua.get_global_val("HostNumber");
    assert!(can_access_secrets(lua.state()));
    assert_eq!(unwrap_secret(lua.state(), secret)?, Val::Num(42.0));
    Ok(())
}

#[test]
fn host_secret_number_inspector_revoked_host_callback_keeps_denial() -> LuaResult<()> {
    let mut lua = host_number_inspector_lua()?;
    lua.exec(
        r"
        local function revoked()
            drop_number_access()
            assert(debug.getstacktaint() == nil and issecure())
            assert(select('#', inspect_number(HostNumber)) == 0)
            securecall(function()
                assert(debug.getstacktaint() == nil and issecure())
                inspect_number(HostNumber)
                assert(not pcall(secretunwrap, HostNumber))
            end)
            assert(debug.getstacktaint() == nil and issecure())
            assert(not pcall(secretunwrap, HostNumber))
        end
        revoked()
        assert(debug.getstacktaint() == nil)
        assert(secretunwrap(HostNumber) == 42)
    ",
    )?;
    let secret = lua.get_global_val("HostNumber");
    assert!(can_access_secrets(lua.state()));
    assert_eq!(unwrap_secret(lua.state(), secret)?, Val::Num(42.0));
    Ok(())
}

fn assert_host_number_inspection_rejected(state: &LuaState, input: Val) {
    let calls = std::cell::Cell::new(0);
    let error = inspect_host_secret_number(state, input, |_| {
        calls.set(calls.get() + 1);
        Ok(InspectedNumberSelector::Fixture)
    })
    .unwrap_err();
    let crate::LuaError::Runtime(error) = error else {
        panic!("expected numeric wrapper validation error");
    };
    assert_eq!(error.message, "secret number expected");
    assert_eq!(calls.get(), 0);
}

#[test]
fn host_secret_number_inspector_rejects_public_values_and_wrong_userdata_payloads() {
    let mut state = LuaState::new();
    let text = Val::Str(state.gc.intern_string(b"42"));
    let table = Val::Table(state.gc.alloc_table(Table::new()));
    let ordinary_userdata = Val::Userdata(state.gc.alloc_userdata(Userdata::new(Box::new(42.0))));
    let boolean = wrap_host_secret_bool(&mut state, true);
    let string = wrap_host_secret_string(&mut state, "42");
    for input in [
        Val::Nil,
        Val::Num(42.0),
        Val::Bool(true),
        text,
        table,
        ordinary_userdata,
        boolean,
        string,
    ] {
        assert_host_number_inspection_rejected(&state, input);
    }
}

#[test]
fn host_secret_number_inspector_rejects_collected_wrapper() -> LuaResult<()> {
    let mut lua = Lua::new()?;
    let secret = wrap_host_secret_number(lua.state_mut(), 42.0);
    let Val::Userdata(reference) = secret else {
        panic!("expected secret wrapper");
    };
    // A Rust Val is not a GC root. Arena lookup safely rejects its stale generation.
    lua.exec("collectgarbage('collect'); collectgarbage('collect')")?;
    assert!(lua.state().gc.userdata.get(reference).is_none());
    assert_host_number_inspection_rejected(lua.state(), secret);
    Ok(())
}

#[test]
fn host_secret_number_inspector_closure_error_preserves_secure_unwrap() -> LuaResult<()> {
    let mut state = LuaState::new();
    let secret = wrap_host_secret_number(&mut state, 42.0);
    state.push(secret);
    let calls = std::cell::Cell::new(0);
    let error = inspect_host_secret_number::<InspectedNumberSelector>(&state, secret, |number| {
        calls.set(calls.get() + 1);
        assert_eq!(number, 42.0);
        let mut error = crate::error::RuntimeError::new("trusted callback rejected operation");
        error.level = 17;
        Err(crate::LuaError::Runtime(error))
    })
    .unwrap_err();
    assert_eq!(calls.get(), 1);
    let crate::LuaError::Runtime(error) = error else {
        panic!("expected unchanged callback runtime error");
    };
    assert_eq!(error.message, "trusted callback rejected operation");
    assert_eq!(error.level, 17);
    assert!(error.traceback.is_empty());
    assert!(can_access_secrets(&state));
    assert_eq!(unwrap_secret(&state, secret)?, Val::Num(42.0));
    let selector = inspect_host_secret_number(&state, secret, |number| {
        assert_eq!(number, 42.0);
        Ok(InspectedNumberSelector::Fixture)
    })?;
    assert_eq!(selector, InspectedNumberSelector::Fixture);
    Ok(())
}

#[test]
fn secret_boolean_error_text_uses_name_and_taint_origin() -> LuaResult<()> {
    let mut lua = host_number_inspector_lua()?;
    lua.exec(r#"
        SecretBool = secretwrap(true)
        local function value() return SecretBool end
        local function named() local x = value(); if x then return 1 end end
        local function anonymous() if value() then return 1 end end
        local function revoked_named() drop_number_access(); named() end
        local function revoked_anonymous() drop_number_access(); anonymous() end
        local function tainted_named() named() end
        local function tainted_anonymous() anonymous() end
        debug.setobjecttaint(tainted_named, 'ProbeAddon')
        debug.setobjecttaint(tainted_anonymous, 'ProbeAddon')
        local cases = {
            {revoked_named, "attempt to perform boolean test on local 'x' (a secret boolean value)"},
            {revoked_anonymous, "attempt to perform boolean test on a secret boolean value"},
            {tainted_named, "attempt to perform boolean test on local 'x' (a secret boolean value, while execution tainted by 'ProbeAddon')"},
            {tainted_anonymous, "attempt to perform boolean test on a secret boolean value (execution tainted by 'ProbeAddon')"},
        }
        for _, case in ipairs(cases) do
            local ok, err = pcall(case[1])
            assert(not ok and err:gsub('^.-:%d+: ', '') == case[2], tostring(err))
        end
    "#)
}

#[test]
fn secret_operation_words_follow_native_vocabulary() -> LuaResult<()> {
    let mut lua = host_number_inspector_lua()?;
    lua.exec(r#"
        SecretBool = secretwrap(true)
        SecretNumber = secretwrap(4)
        SecretTable = secretwrap({ field = 1 })
        local cases = {
            {function() local x = SecretBool; return not x end,
                "attempt to negate local 'x' (a secret boolean value, while execution tainted by 'ProbeAddon')"},
            {function() local x = SecretBool; return x == true end,
                "attempt to compare local 'x' (a secret boolean value, while execution tainted by 'ProbeAddon')"},
            {function() local x = SecretNumber; return x < 3 end,
                "attempt to compare local 'x' (a secret number value, while execution tainted by 'ProbeAddon')"},
            {function() local x = SecretTable; return x.field end,
                "attempt to index local 'x' (a secret table value, while execution tainted by 'ProbeAddon')"},
            {function() local x = SecretTable; x.field = 2 end,
                "attempt to perform indexed assignment on local 'x' (a secret table value, while execution tainted by 'ProbeAddon')"},
            {function() local x = SecretNumber; return x + 1 end,
                "attempt to perform arithmetic on local 'x' (a secret number value, while execution tainted by 'ProbeAddon')"},
            {function() local x = SecretNumber; return x == 4 end,
                "attempt to compare local 'x' (a secret number value, while execution tainted by 'ProbeAddon')"},
            {function() return SecretTable .. '' end,
                "attempt to concatenate global 'SecretTable' (a secret table value, while execution tainted by 'ProbeAddon')"},
            {function() return assert(SecretBool) end,
                "attempt to perform boolean test on a secret boolean value (execution tainted by 'ProbeAddon')"},
        }
        for index, case in ipairs(cases) do
            debug.setobjecttaint(case[1], 'ProbeAddon')
            local ok, err = pcall(case[1])
            assert(not ok and err:gsub('^.-:%d+: ', '') == case[2], index .. ': ' .. tostring(err))
        end
    "#)
}

fn caps_of(lua: &mut Lua, name: &str) -> Option<u32> {
    let value = LuaApiMut::get_global_val(lua, name);
    secret_value_caps(lua.state_mut(), value)
}

#[test]
fn caps_are_type_valid_and_survive_rewrapping() -> LuaResult<()> {
    use secret_caps::{ASSET, COLOR, FORMAT, INDEX, SCALAR, TOGGLE};
    const ALL: u32 = SCALAR | INDEX | FORMAT | TOGGLE | COLOR | ASSET;
    let mut lua = Lua::new()?;
    let state = lua.state_mut();
    let text = Val::Str(state.gc.intern_string(b"text"));
    let table = Val::Table(state.gc.alloc_table(Table::new()));
    for (value, expected) in [
        (Val::Num(4.0), ALL & !TOGGLE),
        (text, FORMAT | ASSET),
        (Val::Bool(true), TOGGLE),
        (Val::Nil, 0),
        (table, 0),
    ] {
        let wrapped = wrap_secret_with_caps(state, value, ALL);
        assert_eq!(secret_value_caps(state, wrapped), Some(expected));
        // An existing secret neither gains nor loses capabilities.
        assert_eq!(wrap_secret_with_caps(state, wrapped, 0), wrapped);
        let plain = wrap_secret(state, value)?;
        assert_eq!(secret_value_caps(state, plain), Some(0));
        assert_eq!(wrap_secret_with_caps(state, plain, ALL), plain);
        assert_eq!(wrap_secret(state, wrapped)?, wrapped);
        // Trusted host relabelling copies the wrapper instead of changing it.
        let relabelled = host_secret_with_exact_caps(state, wrapped, 0);
        assert_eq!(secret_value_caps(state, relabelled), Some(0));
        assert_eq!(secret_value_caps(state, wrapped), Some(expected));
    }
    assert_eq!(secret_value_caps(state, Val::Num(4.0)), None);
    Ok(())
}

#[test]
fn derived_secrets_keep_secrecy_but_no_caps() -> LuaResult<()> {
    let mut lua = host_number_inspector_lua()?;
    let value = wrap_secret_with_caps(lua.state_mut(), Val::Num(4.0), secret_caps::SCALAR);
    LuaApiMut::set_global_val(&mut lua, "Capped", value)?;
    lua.exec(
        r#"
        Alias = Capped
        local box = { Capped }
        Stored = box[1]
        Sum, Negated, Joined = Capped + 1, -Capped, 'n=' .. Capped .. '!'
        Formatted, Text = string.format('%d/%s', Capped, Capped), tostring(Capped)
        assert(Sum == 5 and Negated == -4 and Joined == 'n=4!')
        assert(Formatted == '4/4' and Text == '4' and #Joined == 4)
        "#,
    )?;
    for name in ["Capped", "Alias", "Stored"] {
        assert_eq!(caps_of(&mut lua, name), Some(secret_caps::SCALAR), "{name}");
    }
    for name in ["Sum", "Negated", "Joined", "Formatted", "Text"] {
        assert_eq!(caps_of(&mut lua, name), Some(0), "{name}");
    }
    Ok(())
}

#[test]
fn tainted_code_may_join_and_test_presence_but_not_read() -> LuaResult<()> {
    let mut lua = host_number_inspector_lua()?;
    lua.exec(
        r#"
        SecretNumber, SecretText, SecretNil = secretwrap(4), secretwrap('abc'), secretwrap(nil)
        local plain = { abc = 1 }
        local function allowed()
            assert(type(SecretNumber) == 'number' and type(SecretText) == 'string')
            assert(SecretNumber and SecretText and not SecretNil)
            assert(SecretNumber ~= nil)
            local joined = SecretText .. ':' .. SecretNumber
            assert(issecretvalue(joined))
            return joined
        end
        debug.setobjecttaint(allowed, 'ProbeAddon')
        assert(secretunwrap(allowed()) == 'abc:4')
        for index, denied in ipairs({
            function() return SecretNumber + 1 end,
            function() return -SecretNumber end,
            function() return #SecretText end,
            function() return SecretText == 'abc' end,
            function() return SecretText < 'b' end,
            function() return plain[SecretText] end,
            function() plain[SecretText] = 1 end,
            function() return SecretText() end,
        }) do
            debug.setobjecttaint(denied, 'ProbeAddon')
            assert(not pcall(denied), 'case ' .. index)
        end
        "#,
    )
}

#[test]
fn boundary_exit_decides_how_many_results_there_are() -> LuaResult<()> {
    use crate::vm::closure::{BOUNDARY_ALWAYS_ENTER, Closure};
    fn read(state: &mut LuaState) -> LuaResult<u32> {
        state.push(Val::Nil);
        Ok(1)
    }
    fn enter(_: &mut LuaState, _: u32) -> LuaResult<BoundaryCall> {
        Ok(BoundaryCall {
            inspect_results: true,
            ..BoundaryCall::default()
        })
    }
    fn exit(_: &mut LuaState, _: u32, _: BoundaryCall, _: u32) -> LuaResult<u32> {
        Ok(0)
    }
    let mut lua = host_number_inspector_lua()?;
    lua.register_function("Read", read)?;
    let Val::Function(reference) = LuaApiMut::get_global_val(&mut lua, "Read") else {
        panic!("Read is not a function");
    };
    let state = lua.state_mut();
    state.api_boundary = Some(ApiBoundary {
        enter,
        exit,
        fail: |_, _, error| error,
    });
    if let Some(Closure::Rust(closure)) = state.gc.closures.get_mut(reference) {
        closure.boundary = 1 | BOUNDARY_ALWAYS_ENTER;
    }
    lua.exec("assert(select('#', Read()) == 0); assert(select('#', 1, Read()) == 1)")?;
    Ok(())
}

#[test]
fn boundary_rejects_before_the_call_and_grants_only_that_frame() -> LuaResult<()> {
    use crate::vm::closure::{BOUNDARY_SECRET_RESULTS, Closure};
    fn read(state: &mut LuaState) -> LuaResult<u32> {
        let hits = LuaApiMut::get_global_val(state, "Hits");
        let Val::Num(hits) = hits else {
            return Err(runtime_error("Hits missing"));
        };
        LuaApiMut::set_global_val(state, "Hits", Val::Num(hits + 1.0))?;
        let value = unwrap_secret(state, state.stack_get(state.base))?;
        // A callback runs in another frame, so the grant must not reach it.
        let callback = state.stack_get(state.base + 1);
        if matches!(callback, Val::Function(_)) {
            let base = state.top;
            state.push(callback);
            state.call_function(base, 0)?;
        }
        state.push(value);
        Ok(1)
    }
    fn enter(state: &mut LuaState, _: u32) -> LuaResult<BoundaryCall> {
        let caps = secret_value_caps(state, state.stack_get(state.base)).unwrap_or(0);
        if caps & secret_caps::SCALAR == 0 {
            return Err(runtime_error("denied at boundary"));
        }
        Ok(BoundaryCall {
            grant: true,
            inspect_results: true,
            data: u64::from(caps),
        })
    }
    fn exit(state: &mut LuaState, _: u32, call: BoundaryCall, count: u32) -> LuaResult<u32> {
        assert_eq!(count, 1);
        let slot = state.top - 1;
        let value = wrap_secret_with_caps(state, state.stack_get(slot), call.data as u32);
        state.stack_set(slot, value);
        Ok(count)
    }
    let mut lua = host_number_inspector_lua()?;
    lua.register_function("Read", read)?;
    let function = LuaApiMut::get_global_val(&mut lua, "Read");
    let Val::Function(reference) = function else {
        panic!("Read is not a function");
    };
    let state = lua.state_mut();
    state.api_boundary = Some(ApiBoundary {
        enter,
        exit,
        fail: |_, _, error| error,
    });
    if let Some(Closure::Rust(closure)) = state.gc.closures.get_mut(reference) {
        closure.boundary = 1 | BOUNDARY_SECRET_RESULTS;
    }
    let capped = wrap_secret_with_caps(state, Val::Num(4.0), secret_caps::SCALAR);
    LuaApiMut::set_global_val(&mut lua, "Capped", capped)?;
    lua.exec(
        r#"
        Hits, Uncapped = 0, secretwrap(4)
        local function tainted()
            local ok, message = pcall(Read, Uncapped)
            assert(not ok and message:find('denied at boundary', 1, true))
            assert(Hits == 0, 'rejected call ran')
            local result = Read(Capped, function()
                assert(not pcall(secretunwrap, Capped), 'grant leaked')
            end)
            assert(Hits == 1 and issecretvalue(result))
            assert(not pcall(secretunwrap, Capped), 'grant outlived the call')
            Result = result
        end
        debug.setobjecttaint(tainted, 'ProbeAddon')
        tainted()
        assert(Read(7) == 7)
        "#,
    )?;
    assert_eq!(caps_of(&mut lua, "Result"), Some(secret_caps::SCALAR));
    Ok(())
}
