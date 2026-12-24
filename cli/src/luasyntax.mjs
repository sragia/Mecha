// A Lua 5.1 syntax checker. It accepts exactly what the client's compiler accepts (so no `goto`,
// `//` or bit operators) and stops at the first error. It also collects API references, which
// `mecha check` compares with the 12.2 API manifest.

export class LuaSyntaxError extends Error {
  constructor(message, line) {
    super(message);
    this.line = line;
  }
}

const KEYWORDS = new Set(
  'and break do else elseif end false for function if in local nil not or repeat return then true until while'.split(' '),
);
const BINARY = {
  or: [1, 1], and: [2, 2],
  '<': [3, 3], '>': [3, 3], '<=': [3, 3], '>=': [3, 3], '~=': [3, 3], '==': [3, 3],
  '..': [5, 4], '+': [6, 6], '-': [6, 6], '*': [7, 7], '/': [7, 7], '%': [7, 7], '^': [10, 9],
};
const UNARY_PRIORITY = 8;
const MAX_LOCALS = 200;
const MAX_DEPTH = 200;

const NAME = /[A-Za-z_\x80-\uffff][A-Za-z0-9_\x80-\uffff]*/y;
const NUMBER = /0[xX][0-9A-Za-z_.]*|(?:\d+\.?\d*|\.\d+)(?:[eE][+-]?)?[0-9A-Za-z_.]*/y;
const VALID_NUMBER = /^(?:0[xX][0-9a-fA-F]+|(?:\d+\.?\d*|\.\d+)(?:[eE][+-]?\d+)?)$/;

class Lexer {
  constructor(source) {
    this.src = source;
    this.pos = 0;
    this.line = 1;
    if (source.charCodeAt(0) === 0xfeff) this.pos = 1;
    if (source[this.pos] === '#') while (this.pos < source.length && source[this.pos] !== '\n') this.pos++;
  }

  longBracket() {
    const open = /\[(=*)\[/y;
    open.lastIndex = this.pos;
    const match = open.exec(this.src);
    if (!match) return null;
    const startLine = this.line;
    const start = this.pos + match[0].length;
    const end = this.src.indexOf(`]${match[1]}]`, start);
    if (end < 0) throw new LuaSyntaxError("unfinished long string/comment near '<eof>'", startLine);
    const value = this.src.slice(start, end);
    for (let i = value.indexOf('\n'); i >= 0; i = value.indexOf('\n', i + 1)) this.line++;
    this.pos = end + match[1].length + 2;
    return value;
  }

  string(quote) {
    const start = this.pos++;
    for (;;) {
      const c = this.src[this.pos];
      if (c === undefined) throw new LuaSyntaxError("unfinished string near '<eof>'", this.line);
      if (c === '\n') throw new LuaSyntaxError(`unfinished string near '${this.src.slice(start, this.pos)}'`, this.line);
      if (c === '\\') {
        const next = this.src[this.pos + 1];
        if (next === '\n') this.line++;
        const digits = /\d{1,3}/y;
        digits.lastIndex = this.pos + 1;
        const escape = digits.exec(this.src);
        if (escape && Number(escape[0]) > 255) throw new LuaSyntaxError('escape sequence too large', this.line);
        this.pos += next === '\r' && this.src[this.pos + 2] === '\n' ? (this.line++, 3) : 2;
        continue;
      }
      this.pos++;
      if (c === quote) return this.src.slice(start + 1, this.pos - 1);
    }
  }

  next() {
    const { src } = this;
    for (;;) {
      const c = src[this.pos];
      if (c === undefined) return { type: '<eof>', line: this.line };
      if (c === '\n') { this.line++; this.pos++; continue; }
      if (c === ' ' || c === '\t' || c === '\r' || c === '\v' || c === '\f') { this.pos++; continue; }
      if (c === '-' && src[this.pos + 1] === '-') {
        this.pos += 2;
        if (src[this.pos] === '[' && this.longBracket() !== null) continue;
        while (this.pos < src.length && src[this.pos] !== '\n') this.pos++;
        continue;
      }
      const line = this.line;
      if (c === '"' || c === "'") return { type: '<string>', value: this.string(c), line };
      if (c === '[') {
        const value = this.longBracket();
        if (value !== null) return { type: '<string>', value, line: this.line };
      }
      NUMBER.lastIndex = this.pos;
      const number = NUMBER.exec(src);
      if (number) {
        if (!VALID_NUMBER.test(number[0])) throw new LuaSyntaxError(`malformed number near '${number[0]}'`, line);
        this.pos += number[0].length;
        return { type: '<number>', value: number[0], line };
      }
      NAME.lastIndex = this.pos;
      const name = NAME.exec(src);
      if (name) {
        this.pos += name[0].length;
        return KEYWORDS.has(name[0]) ? { type: name[0], line } : { type: '<name>', value: name[0], line };
      }
      const three = src.substr(this.pos, 3);
      if (three === '...') { this.pos += 3; return { type: '...', line }; }
      const two = three.slice(0, 2);
      if (two === '..' || two === '==' || two === '~=' || two === '<=' || two === '>=') {
        this.pos += 2;
        return { type: two, line };
      }
      if ('+-*/%^#<>=(){}[];:,.'.includes(c)) { this.pos++; return { type: c, line }; }
      throw new LuaSyntaxError(`unexpected symbol near '${c}'`, line);
    }
  }
}

class Parser {
  constructor(source) {
    this.lexer = new Lexer(source);
    this.token = this.lexer.next();
    this.ahead = null;
    this.previousLine = 1;
    this.depth = 0;
    this.fn = { vararg: true, locals: 0, parent: null, scopes: [new Set()] };
    this.refs = new Map();
  }

  advance() {
    this.previousLine = this.token.line;
    const token = this.token;
    this.token = this.ahead ?? this.lexer.next();
    this.ahead = null;
    return token;
  }

  peek() {
    return (this.ahead ??= this.lexer.next());
  }

  fail(message, line = this.token.line) {
    const { type, value } = this.token;
    throw new LuaSyntaxError(`${message} near '${value ?? type}'`, line);
  }

  accept(type) {
    if (this.token.type !== type) return false;
    this.advance();
    return true;
  }

  expect(type) {
    if (this.token.type !== type) this.fail(`'${type}' expected`);
    return this.advance();
  }

  close(type, opener, line) {
    if (this.token.type === type) return this.advance();
    if (line === this.token.line) this.fail(`'${type}' expected`);
    return this.fail(`'${type}' expected (to close '${opener}' at line ${line})`);
  }

  nest(run) {
    if (++this.depth > MAX_DEPTH) this.fail('chunk has too many syntax levels');
    run();
    this.depth--;
  }

  declare(name) {
    this.fn.scopes.at(-1).add(name);
    if (++this.fn.locals > MAX_LOCALS) this.fail('function has more than 200 local variables');
  }

  isLocal(name) {
    for (let fn = this.fn; fn; fn = fn.parent) if (fn.scopes.some((scope) => scope.has(name))) return true;
    return false;
  }

  reference(name, line) {
    if (!this.refs.has(name)) this.refs.set(name, line);
  }

  scoped(run) {
    const locals = this.fn.locals;
    this.fn.scopes.push(new Set());
    run();
    this.fn.scopes.pop();
    this.fn.locals = locals;
  }

  block() {
    this.scoped(() => this.statements());
  }

  atBlockEnd() {
    return ['<eof>', 'end', 'else', 'elseif', 'until'].includes(this.token.type);
  }

  statements() {
    this.nest(() => {
      while (!this.atBlockEnd()) {
        const last = this.statement();
        this.accept(';');
        if (last) {
          if (!this.atBlockEnd()) this.fail("'end' expected");
          break;
        }
      }
    });
  }

  statement() {
    const { type, line } = this.token;
    switch (type) {
      case 'if':
        do {
          this.advance();
          this.expression();
          this.expect('then');
          this.block();
        } while (this.token.type === 'elseif');
        if (this.accept('else')) this.block();
        this.close('end', 'if', line);
        return false;
      case 'while':
        this.advance();
        this.expression();
        this.expect('do');
        this.loop(() => this.block());
        this.close('end', 'while', line);
        return false;
      case 'do':
        this.advance();
        this.block();
        this.close('end', 'do', line);
        return false;
      case 'for':
        this.forStatement(line);
        return false;
      case 'repeat':
        this.advance();
        this.scoped(() => {
          this.loop(() => this.statements());
          this.close('until', 'repeat', line);
          this.expression();
        });
        return false;
      case 'function': {
        this.advance();
        const name = this.expect('<name>').value;
        let method = false;
        while (this.token.type === '.' || this.token.type === ':') {
          method = this.advance().type === ':';
          this.expect('<name>');
          if (method) break;
        }
        void name;
        this.functionBody(method, line);
        return false;
      }
      case 'local':
        this.advance();
        if (this.accept('function')) {
          this.declare(this.expect('<name>').value);
          this.functionBody(false, line);
          return false;
        }
        this.localStatement();
        return false;
      case 'return':
        this.advance();
        if (!this.atBlockEnd() && this.token.type !== ';') this.expressionList();
        return true;
      case 'break':
        this.advance();
        if (!this.fn.loops) throw new LuaSyntaxError(`no loop to break near '${this.token.value ?? this.token.type}'`, line);
        return true;
      default:
        this.expressionStatement();
        return false;
    }
  }

  loop(run) {
    this.fn.loops = (this.fn.loops ?? 0) + 1;
    run();
    this.fn.loops--;
  }

  forStatement(line) {
    this.advance();
    const names = [this.expect('<name>').value];
    if (this.accept('=')) {
      this.expression();
      this.expect(',');
      this.expression();
      if (this.accept(',')) this.expression();
    } else {
      while (this.accept(',')) names.push(this.expect('<name>').value);
      if (!this.accept('in')) this.fail("'=' or 'in' expected");
      this.expressionList();
    }
    this.expect('do');
    this.scoped(() => {
      this.fn.locals += 3;
      names.forEach((name) => this.declare(name));
      this.loop(() => this.block());
    });
    this.close('end', 'for', line);
  }

  localStatement() {
    const names = [];
    do names.push(this.expect('<name>').value);
    while (this.accept(','));
    if (this.accept('=')) this.expressionList();
    names.forEach((name) => this.declare(name));
  }

  expressionStatement() {
    let kind = this.suffixed();
    if (kind === 'call' && this.token.type !== '=' && this.token.type !== ',') return;
    while (this.accept(',')) {
      if (kind !== 'variable') this.fail('syntax error');
      kind = this.suffixed();
    }
    if (kind !== 'variable') this.fail('syntax error');
    this.expect('=');
    this.expressionList();
  }

  expressionList() {
    do this.expression();
    while (this.accept(','));
  }

  primary() {
    const { type, value, line } = this.token;
    if (type === '<name>') {
      this.advance();
      return { kind: 'variable', global: this.isLocal(value) ? null : value, line };
    }
    if (type === '(') {
      this.advance();
      this.expression();
      this.close(')', '(', line);
      return { kind: 'parenthesized', global: null, line };
    }
    return this.fail('unexpected symbol');
  }

  /** Parses a prefix expression and returns 'variable', 'call' or 'parenthesized'. */
  suffixed() {
    let { kind, global, line } = this.primary();
    if (global) this.reference(global, line);
    for (;;) {
      switch (this.token.type) {
        case '.': {
          this.advance();
          const field = this.expect('<name>');
          if (global && /^C_/.test(global)) this.reference(`${global}.${field.value}`, field.line);
          global = null;
          kind = 'variable';
          break;
        }
        case '[':
          this.advance();
          this.expression();
          this.expect(']');
          global = null;
          kind = 'variable';
          break;
        case ':':
          this.advance();
          this.expect('<name>');
          this.callArguments();
          global = null;
          kind = 'call';
          break;
        case '(':
        case '<string>':
        case '{':
          this.callArguments();
          global = null;
          kind = 'call';
          break;
        default:
          return kind;
      }
    }
  }

  callArguments() {
    const { type, line } = this.token;
    if (type === '<string>') return void this.advance();
    if (type === '{') return this.table();
    if (type !== '(') return this.fail('function arguments expected');
    if (line !== this.previousLine) this.fail('ambiguous syntax (function call x new statement)');
    this.advance();
    if (this.token.type !== ')') this.expressionList();
    this.close(')', '(', line);
  }

  table() {
    const { line } = this.expect('{');
    while (this.token.type !== '}') {
      if (this.token.type === '[') {
        this.advance();
        this.expression();
        this.expect(']');
        this.expect('=');
      } else if (this.token.type === '<name>' && this.peek().type === '=') {
        this.advance();
        this.advance();
      }
      this.expression();
      if (!this.accept(',') && !this.accept(';')) break;
    }
    this.close('}', '{', line);
  }

  functionBody(method, line) {
    this.fn = { vararg: false, locals: 0, parent: this.fn, scopes: [new Set()] };
    if (method) this.declare('self');
    this.expect('(');
    if (this.token.type !== ')') {
      do {
        if (this.accept('...')) { this.fn.vararg = true; break; }
        if (this.token.type !== '<name>') this.fail("<name> or '...' expected");
        this.declare(this.advance().value);
      } while (this.accept(','));
    }
    this.expect(')');
    this.statements();
    this.close('end', 'function', line);
    this.fn = this.fn.parent;
  }

  expression(limit = 0) {
    this.nest(() => {
      const { type, line } = this.token;
      if (type === 'not' || type === '-' || type === '#') {
        this.advance();
        this.expression(UNARY_PRIORITY);
      } else if (['<number>', '<string>', 'nil', 'true', 'false'].includes(type)) {
        this.advance();
      } else if (type === '...') {
        if (!this.fn.vararg) this.fail("cannot use '...' outside a vararg function");
        this.advance();
      } else if (type === '{') {
        this.table();
      } else if (type === 'function') {
        this.advance();
        this.functionBody(false, line);
      } else {
        this.suffixed();
      }
      for (let op = BINARY[this.token.type]; op && op[0] > limit; op = BINARY[this.token.type]) {
        this.advance();
        this.expression(op[1]);
      }
    });
  }
}

/** Returns `{ error: null | { message, line }, refs: Map<name, line> }`. */
export function checkLua(source) {
  const result = { error: null, refs: new Map() };
  try {
    const parser = new Parser(source);
    result.refs = parser.refs;
    parser.statements();
    if (parser.token.type !== '<eof>') parser.fail("'<eof>' expected");
  } catch (error) {
    if (!(error instanceof LuaSyntaxError)) throw error;
    result.error = { message: error.message, line: error.line };
  }
  return result;
}
