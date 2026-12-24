//! 12.2: whatever a function computes from a secret argument is secret, also for a
//! secure caller. A table in the result stays readable; the values in it are secret.
use wow_ui_sim::lua_api::WowLuaEnv;

/// Defines three functions. `RevealSecret(value)` checks that every value is secret and
/// returns it in plain form, for secure code. `AssertAllSecret(value)` only checks.
/// `AssertSecretCall(query, count, secrets, plain)` checks that `query` accepts the
/// secret arguments, or fails, like the plain ones, and that its results are secret.
/// `public` is a set of field names that the documentation marks `NeverSecret`.
pub fn install_reveal_secret(env: &WowLuaEnv) {
    env.exec(
        r#"
        function AssertAllSecret(value, public, name)
            if issecretvalue(value) then return end
            assert(type(value) == 'table', (name or 'a result of a secret argument') .. ' is secret')
            for key, field in pairs(value) do
                if public and public[key] then
                    assert(not issecretvalue(field), key .. ' is never secret')
                else
                    AssertAllSecret(field, public, key)
                end
            end
        end
        function RevealSecret(value, public, name)
            if type(value) == 'table' and not issecretvalue(value) then
                local copy = {}
                for key, field in pairs(value) do
                    assert(not issecretvalue(key), 'field names stay public')
                    if public and public[key] then
                        assert(not issecretvalue(field), key .. ' is never secret')
                        copy[key] = field
                    else
                        copy[key] = RevealSecret(field, public, key)
                    end
                end
                return copy
            end
            assert(issecretvalue(value), (name or 'a result of a secret argument') .. ' is secret')
            assert(not hasanysecretvalues(secretunwrap(value)), 'wrapped once')
                return secretunwrap(value)
            end
            local function assertSame(actual, expected)
                assert(type(actual) == type(expected))
                if type(expected) ~= 'table' then return assert(actual == expected) end
                for key, value in pairs(expected) do assertSame(actual[key], value) end
                for key in pairs(actual) do assert(expected[key] ~= nil) end
            end
            -- The plain form of tooltip data whose fields are all secret if `secret`, except
            -- those that follow from the called function.
            local function plainTooltip(value)
                if type(value) ~= 'table' or issecretvalue(value) then return RevealSecret(value) end
                local copy = setmetatable({}, getmetatable(value))
                for key, field in pairs(value) do
                    if key == 'type' or key == 'dataInstanceID' or type(field) == 'function' then
                        assert(not issecretvalue(field))
                        copy[key] = field
                    else
                        copy[key] = plainTooltip(field)
                    end
                end
                return copy
            end
            function PlainTooltip(secret, ...)
                if not secret or select('#', ...) ~= 1 or type((...)) ~= 'table' then return ... end
                return plainTooltip((...))
            end
            local function pack(...) return {n = select('#', ...), ...} end
            function AssertSecretCall(query, count, secrets, plain, public)
                local got = pack(pcall(query, unpack(secrets, 1, count)))
                local want = pack(pcall(query, unpack(plain, 1, count)))
                assert(got[1] == want[1] and got.n == want.n, 'a secret acts like its plain value')
                for index = 2, got[1] and got.n or 1 do
                    local value, expected = got[index], want[index]
                    if expected == nil then
                        assert(not issecretvalue(value) and value == nil)
                    elseif issecure() then
                        assertSame(RevealSecret(value, public), expected)
                    else
                        AssertAllSecret(value, public)
                        assert(issecretvalue(value) == (type(expected) ~= 'table'))
                    end
                end
                return got[1], got[2]
            end
        "#,
    )
    .expect("install RevealSecret");
}
