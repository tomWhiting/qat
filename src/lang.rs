//! Languages: what each one looks like to the lexer, and how a file is matched to one.

use std::path::Path;

/// How a language's text is rendered.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// Lexed and highlighted.
    Code,
    /// Rendered as formatted prose.
    Markdown,
    /// Passed through as is.
    Plain,
}

/// `'x'` is a character; `'a` is a lifetime or label.
pub const CHAR_LIFETIME: u16 = 1;
/// `name!` is a macro call.
pub const MACRO_BANG: u16 = 1 << 1;
/// `#[...]` and `#![...]` are attributes.
pub const HASH_ATTR: u16 = 1 << 2;
/// `#word` at the start of a line is a preprocessor directive.
pub const PREPROC: u16 = 1 << 3;
/// `@name` is a decorator or annotation.
pub const DECORATOR: u16 = 1 << 4;
/// `$name`, `${...}` and `$1` are variables.
pub const DOLLAR_VAR: u16 = 1 << 5;
/// A capitalised identifier is a type; an all-capitals one is a constant.
pub const UPPER_TYPE: u16 = 1 << 6;
/// `r"..."` and `r#"..."#` are raw strings; `b"..."` is a byte string.
pub const RAW_STRINGS: u16 = 1 << 7;
/// An identifier or string followed by `:` is a key.
pub const KEY_COLON: u16 = 1 << 8;
/// An identifier at the start of a line followed by `=` is a key.
pub const KEY_EQUALS: u16 = 1 << 9;
/// `[name]` at the start of a line is a section header.
pub const SECTIONS: u16 = 1 << 10;
/// `"""` and `'''` delimit strings that may span lines.
pub const TRIPLE_QUOTES: u16 = 1 << 11;
/// Block comments nest.
pub const NESTED_COMMENTS: u16 = 1 << 12;
/// Single-quoted strings have no escapes.
pub const RAW_SINGLE_QUOTES: u16 = 1 << 13;
/// Keywords match in any case. The list holds them in upper case.
pub const CASELESS: u16 = 1 << 14;
/// Every physical line is a separate document, even after malformed input.
pub const RECORD_LINES: u16 = 1 << 15;

/// What the lexer needs to know about a language.
pub struct Lang {
    /// The name `--language` accepts, and the one `--list-languages` shows.
    pub name: &'static str,
    /// Extensions and other names that select this language.
    pub aliases: &'static [&'static str],
    /// Whole file names that select this language.
    pub files: &'static [&'static str],
    pub kind: Kind,
    pub line_comments: &'static [&'static [u8]],
    pub block_comment: Option<(&'static [u8], &'static [u8])>,
    /// Bytes that open a string.
    pub quotes: &'static [u8],
    /// The subset of `quotes` whose strings may span lines.
    pub multiline_quotes: &'static [u8],
    /// Sorted, so membership is a binary search.
    pub keywords: &'static [&'static [u8]],
    /// Sorted.
    pub types: &'static [&'static [u8]],
    /// Sorted.
    pub constants: &'static [&'static [u8]],
    pub flags: u16,
}

impl Lang {
    pub const fn has(&self, flag: u16) -> bool {
        self.flags & flag != 0
    }

    /// Whether `word` is one of this language's keywords.
    pub fn has_keyword(&self, word: &[u8]) -> bool {
        if !self.has(CASELESS) {
            return contains(self.keywords, word);
        }
        let mut upper = [0; 16];
        let Some(buf) = upper.get_mut(..word.len()) else {
            return false;
        };
        buf.copy_from_slice(word);
        buf.make_ascii_uppercase();
        contains(self.keywords, buf)
    }
}

const fn code(name: &'static str) -> Lang {
    Lang {
        name,
        aliases: &[],
        files: &[],
        kind: Kind::Code,
        line_comments: &[],
        block_comment: None,
        quotes: b"\"",
        multiline_quotes: b"",
        keywords: &[],
        types: &[],
        constants: &[],
        flags: 0,
    }
}

const C_BLOCK: Option<(&[u8], &[u8])> = Some((b"/*", b"*/"));
const C_LINE: &[&[u8]] = &[b"//"];
const HASH_LINE: &[&[u8]] = &[b"#"];

pub static PLAIN: Lang = Lang {
    aliases: &["txt", "text", "log"],
    kind: Kind::Plain,
    ..code("plain")
};

pub static MARKDOWN: Lang = Lang {
    aliases: &["md", "markdown", "mdown", "mkd", "mdx"],
    kind: Kind::Markdown,
    ..code("markdown")
};

pub static RUST: Lang = Lang {
    aliases: &["rs"],
    line_comments: C_LINE,
    block_comment: C_BLOCK,
    quotes: b"\"'",
    multiline_quotes: b"\"",
    keywords: &[
        b"as",
        b"async",
        b"await",
        b"break",
        b"const",
        b"continue",
        b"crate",
        b"dyn",
        b"else",
        b"enum",
        b"extern",
        b"fn",
        b"for",
        b"if",
        b"impl",
        b"in",
        b"let",
        b"loop",
        b"match",
        b"mod",
        b"move",
        b"mut",
        b"pub",
        b"ref",
        b"return",
        b"static",
        b"struct",
        b"super",
        b"trait",
        b"type",
        b"union",
        b"unsafe",
        b"use",
        b"where",
        b"while",
        b"yield",
    ],
    types: &[
        b"bool", b"char", b"f32", b"f64", b"i128", b"i16", b"i32", b"i64", b"i8", b"isize", b"str",
        b"u128", b"u16", b"u32", b"u64", b"u8", b"usize",
    ],
    constants: &[
        b"Err", b"None", b"Ok", b"Self", b"Some", b"false", b"self", b"true",
    ],
    flags: CHAR_LIFETIME | MACRO_BANG | HASH_ATTR | UPPER_TYPE | RAW_STRINGS | NESTED_COMMENTS,
    ..code("rust")
};

const C_KEYWORDS: &[&[u8]] = &[
    b"auto",
    b"break",
    b"case",
    b"const",
    b"continue",
    b"default",
    b"do",
    b"else",
    b"enum",
    b"extern",
    b"for",
    b"goto",
    b"if",
    b"inline",
    b"register",
    b"restrict",
    b"return",
    b"sizeof",
    b"static",
    b"struct",
    b"switch",
    b"typedef",
    b"union",
    b"volatile",
    b"while",
];

const C_TYPES: &[&[u8]] = &[
    b"bool",
    b"char",
    b"double",
    b"float",
    b"int",
    b"int16_t",
    b"int32_t",
    b"int64_t",
    b"int8_t",
    b"long",
    b"ptrdiff_t",
    b"short",
    b"signed",
    b"size_t",
    b"ssize_t",
    b"uint16_t",
    b"uint32_t",
    b"uint64_t",
    b"uint8_t",
    b"uintptr_t",
    b"unsigned",
    b"void",
];

pub static C: Lang = Lang {
    aliases: &["c", "h"],
    line_comments: C_LINE,
    block_comment: C_BLOCK,
    quotes: b"\"'",
    keywords: C_KEYWORDS,
    types: C_TYPES,
    constants: &[b"NULL", b"false", b"true"],
    flags: PREPROC,
    ..code("c")
};

pub static CPP: Lang = Lang {
    aliases: &["cpp", "cc", "cxx", "hpp", "hh", "hxx", "c++"],
    line_comments: C_LINE,
    block_comment: C_BLOCK,
    quotes: b"\"'",
    keywords: &[
        b"alignas",
        b"auto",
        b"break",
        b"case",
        b"catch",
        b"class",
        b"co_await",
        b"co_return",
        b"co_yield",
        b"concept",
        b"const",
        b"consteval",
        b"constexpr",
        b"continue",
        b"decltype",
        b"default",
        b"delete",
        b"do",
        b"else",
        b"enum",
        b"explicit",
        b"export",
        b"extern",
        b"for",
        b"friend",
        b"goto",
        b"if",
        b"inline",
        b"mutable",
        b"namespace",
        b"new",
        b"noexcept",
        b"operator",
        b"override",
        b"private",
        b"protected",
        b"public",
        b"requires",
        b"return",
        b"sizeof",
        b"static",
        b"static_assert",
        b"struct",
        b"switch",
        b"template",
        b"throw",
        b"try",
        b"typedef",
        b"typename",
        b"union",
        b"using",
        b"virtual",
        b"volatile",
        b"while",
    ],
    types: C_TYPES,
    constants: &[b"NULL", b"false", b"nullptr", b"this", b"true"],
    flags: PREPROC | UPPER_TYPE,
    ..code("cpp")
};

pub static GO: Lang = Lang {
    aliases: &["go"],
    line_comments: C_LINE,
    block_comment: C_BLOCK,
    quotes: b"\"'`",
    multiline_quotes: b"`",
    keywords: &[
        b"break",
        b"case",
        b"chan",
        b"const",
        b"continue",
        b"default",
        b"defer",
        b"else",
        b"fallthrough",
        b"for",
        b"func",
        b"go",
        b"goto",
        b"if",
        b"import",
        b"interface",
        b"map",
        b"package",
        b"range",
        b"return",
        b"select",
        b"struct",
        b"switch",
        b"type",
        b"var",
    ],
    types: &[
        b"any",
        b"bool",
        b"byte",
        b"complex128",
        b"complex64",
        b"error",
        b"float32",
        b"float64",
        b"int",
        b"int16",
        b"int32",
        b"int64",
        b"int8",
        b"rune",
        b"string",
        b"uint",
        b"uint16",
        b"uint32",
        b"uint64",
        b"uint8",
        b"uintptr",
    ],
    constants: &[b"false", b"iota", b"nil", b"true"],
    ..code("go")
};

pub static PYTHON: Lang = Lang {
    aliases: &["py", "pyi", "pyw", "python3"],
    files: &["SConstruct", "SConscript"],
    line_comments: HASH_LINE,
    quotes: b"\"'",
    keywords: &[
        b"and",
        b"as",
        b"assert",
        b"async",
        b"await",
        b"break",
        b"class",
        b"continue",
        b"def",
        b"del",
        b"elif",
        b"else",
        b"except",
        b"finally",
        b"for",
        b"from",
        b"global",
        b"if",
        b"import",
        b"in",
        b"is",
        b"lambda",
        b"match",
        b"nonlocal",
        b"not",
        b"or",
        b"pass",
        b"raise",
        b"return",
        b"try",
        b"while",
        b"with",
        b"yield",
    ],
    types: &[
        b"bool", b"bytes", b"dict", b"float", b"int", b"list", b"object", b"set", b"str", b"tuple",
    ],
    constants: &[b"False", b"None", b"True", b"cls", b"self"],
    flags: DECORATOR | UPPER_TYPE | TRIPLE_QUOTES,
    ..code("python")
};

const JS_KEYWORDS: &[&[u8]] = &[
    b"abstract",
    b"as",
    b"async",
    b"await",
    b"break",
    b"case",
    b"catch",
    b"class",
    b"const",
    b"continue",
    b"debugger",
    b"declare",
    b"default",
    b"delete",
    b"do",
    b"else",
    b"enum",
    b"export",
    b"extends",
    b"finally",
    b"for",
    b"from",
    b"function",
    b"if",
    b"implements",
    b"import",
    b"in",
    b"instanceof",
    b"interface",
    b"keyof",
    b"let",
    b"new",
    b"of",
    b"private",
    b"protected",
    b"public",
    b"readonly",
    b"return",
    b"satisfies",
    b"static",
    b"switch",
    b"throw",
    b"try",
    b"type",
    b"typeof",
    b"var",
    b"void",
    b"while",
    b"with",
    b"yield",
];

pub static JAVASCRIPT: Lang = Lang {
    aliases: &[
        "js",
        "mjs",
        "cjs",
        "jsx",
        "ts",
        "tsx",
        "mts",
        "cts",
        "typescript",
        "node",
        "deno",
        "bun",
    ],
    line_comments: C_LINE,
    block_comment: C_BLOCK,
    quotes: b"\"'`",
    multiline_quotes: b"`",
    keywords: JS_KEYWORDS,
    types: &[
        b"any", b"bigint", b"boolean", b"never", b"number", b"object", b"string", b"symbol",
        b"unknown",
    ],
    constants: &[
        b"NaN",
        b"false",
        b"null",
        b"super",
        b"this",
        b"true",
        b"undefined",
    ],
    flags: DECORATOR | UPPER_TYPE | DOLLAR_VAR,
    ..code("javascript")
};

pub static JAVA: Lang = Lang {
    aliases: &[
        "java", "kt", "kts", "kotlin", "scala", "groovy", "gradle", "cs", "csharp",
    ],
    line_comments: C_LINE,
    block_comment: C_BLOCK,
    quotes: b"\"'",
    keywords: &[
        b"abstract",
        b"break",
        b"case",
        b"catch",
        b"class",
        b"companion",
        b"const",
        b"continue",
        b"data",
        b"default",
        b"do",
        b"else",
        b"enum",
        b"extends",
        b"final",
        b"finally",
        b"for",
        b"fun",
        b"if",
        b"implements",
        b"import",
        b"in",
        b"instanceof",
        b"interface",
        b"is",
        b"namespace",
        b"new",
        b"object",
        b"open",
        b"override",
        b"package",
        b"private",
        b"protected",
        b"public",
        b"record",
        b"return",
        b"sealed",
        b"static",
        b"switch",
        b"synchronized",
        b"throw",
        b"throws",
        b"try",
        b"using",
        b"val",
        b"var",
        b"when",
        b"while",
    ],
    types: &[
        b"boolean", b"byte", b"char", b"double", b"float", b"int", b"long", b"short", b"string",
        b"void",
    ],
    constants: &[b"false", b"null", b"super", b"this", b"true"],
    flags: DECORATOR | UPPER_TYPE,
    ..code("java")
};

pub static SHELL: Lang = Lang {
    aliases: &[
        "sh", "bash", "zsh", "ksh", "fish", "ash", "dash", "shell", "envrc", "ebuild",
    ],
    files: &[
        ".bashrc",
        ".bash_profile",
        ".profile",
        ".zshrc",
        ".zshenv",
        ".zprofile",
        ".envrc",
    ],
    line_comments: HASH_LINE,
    quotes: b"\"'",
    multiline_quotes: b"\"'",
    keywords: &[
        b"alias",
        b"case",
        b"cd",
        b"declare",
        b"do",
        b"done",
        b"echo",
        b"elif",
        b"else",
        b"esac",
        b"eval",
        b"exec",
        b"exit",
        b"export",
        b"fi",
        b"for",
        b"function",
        b"if",
        b"in",
        b"local",
        b"printf",
        b"readonly",
        b"return",
        b"select",
        b"set",
        b"shift",
        b"source",
        b"then",
        b"trap",
        b"unset",
        b"until",
        b"while",
    ],
    constants: &[b"false", b"true"],
    flags: DOLLAR_VAR | RAW_SINGLE_QUOTES,
    ..code("shell")
};

pub static MAKE: Lang = Lang {
    aliases: &["mk", "make", "just", "justfile"],
    files: &[
        "Makefile",
        "makefile",
        "GNUmakefile",
        "justfile",
        "Justfile",
        ".justfile",
    ],
    line_comments: HASH_LINE,
    quotes: b"\"'",
    keywords: &[
        b"define", b"else", b"endef", b"endif", b"export", b"if", b"ifdef", b"ifeq", b"ifndef",
        b"ifneq", b"import", b"include", b"mod", b"set",
    ],
    flags: DOLLAR_VAR | KEY_COLON | RAW_SINGLE_QUOTES,
    ..code("make")
};

pub static TOML: Lang = Lang {
    aliases: &["toml", "ini", "cfg", "conf", "editorconfig"],
    files: &["Cargo.lock", ".gitconfig", "Pipfile"],
    line_comments: &[b"#", b";"],
    quotes: b"\"'",
    constants: &[b"false", b"inf", b"nan", b"true"],
    flags: KEY_EQUALS | SECTIONS | TRIPLE_QUOTES,
    ..code("toml")
};

pub static YAML: Lang = Lang {
    aliases: &["yaml", "yml"],
    line_comments: HASH_LINE,
    quotes: b"\"'",
    constants: &[
        b"False", b"Null", b"True", b"false", b"no", b"null", b"off", b"on", b"true", b"yes",
    ],
    flags: KEY_COLON,
    ..code("yaml")
};

pub static JSON: Lang = Lang {
    aliases: &["json", "jsonc", "json5", "geojson", "webmanifest"],
    files: &[".babelrc", ".eslintrc", "flake.lock"],
    line_comments: C_LINE,
    block_comment: C_BLOCK,
    constants: &[b"false", b"null", b"true"],
    flags: KEY_COLON,
    ..code("json")
};

pub static JSONL: Lang = Lang {
    aliases: &["jsonl", "ndjson"],
    constants: JSON.constants,
    flags: KEY_COLON | RECORD_LINES,
    ..code("jsonl")
};

pub static SQL: Lang = Lang {
    aliases: &["sql", "psql", "mysql", "sqlite"],
    line_comments: &[b"--"],
    block_comment: C_BLOCK,
    quotes: b"'\"",
    keywords: &[
        b"ALTER",
        b"AND",
        b"AS",
        b"ASC",
        b"BEGIN",
        b"BY",
        b"CASE",
        b"COMMIT",
        b"CREATE",
        b"DELETE",
        b"DESC",
        b"DISTINCT",
        b"DROP",
        b"ELSE",
        b"END",
        b"EXISTS",
        b"FROM",
        b"GROUP",
        b"HAVING",
        b"IN",
        b"INDEX",
        b"INNER",
        b"INSERT",
        b"INTO",
        b"IS",
        b"JOIN",
        b"KEY",
        b"LEFT",
        b"LIKE",
        b"LIMIT",
        b"NOT",
        b"ON",
        b"OR",
        b"ORDER",
        b"OUTER",
        b"PRIMARY",
        b"REFERENCES",
        b"RETURNING",
        b"RIGHT",
        b"ROLLBACK",
        b"SELECT",
        b"SET",
        b"TABLE",
        b"THEN",
        b"UNION",
        b"UNIQUE",
        b"UPDATE",
        b"VALUES",
        b"VIEW",
        b"WHEN",
        b"WHERE",
        b"WITH",
    ],
    types: &[
        b"BIGINT",
        b"BLOB",
        b"BOOLEAN",
        b"CHAR",
        b"DATE",
        b"DECIMAL",
        b"FLOAT",
        b"INT",
        b"INTEGER",
        b"JSON",
        b"REAL",
        b"SERIAL",
        b"TEXT",
        b"TIMESTAMP",
        b"UUID",
        b"VARCHAR",
    ],
    constants: &[b"FALSE", b"NULL", b"TRUE"],
    flags: CASELESS,
    ..code("sql")
};

pub static LUA: Lang = Lang {
    aliases: &["lua"],
    line_comments: &[b"--"],
    quotes: b"\"'",
    keywords: &[
        b"and",
        b"break",
        b"do",
        b"else",
        b"elseif",
        b"end",
        b"for",
        b"function",
        b"goto",
        b"if",
        b"in",
        b"local",
        b"not",
        b"or",
        b"repeat",
        b"return",
        b"then",
        b"until",
        b"while",
    ],
    constants: &[b"false", b"nil", b"self", b"true"],
    ..code("lua")
};

pub static RUBY: Lang = Lang {
    aliases: &["rb", "ruby", "rake", "gemspec"],
    files: &["Gemfile", "Rakefile", "Vagrantfile"],
    line_comments: HASH_LINE,
    quotes: b"\"'",
    keywords: &[
        b"alias", b"and", b"begin", b"break", b"case", b"class", b"def", b"defined", b"do",
        b"else", b"elsif", b"end", b"ensure", b"for", b"if", b"in", b"module", b"next", b"not",
        b"or", b"redo", b"rescue", b"retry", b"return", b"then", b"undef", b"unless", b"until",
        b"when", b"while", b"yield",
    ],
    constants: &[b"false", b"nil", b"self", b"super", b"true"],
    flags: UPPER_TYPE,
    ..code("ruby")
};

pub static ZIG: Lang = Lang {
    aliases: &["zig", "zon"],
    line_comments: C_LINE,
    quotes: b"\"'",
    keywords: &[
        b"break",
        b"catch",
        b"comptime",
        b"const",
        b"continue",
        b"defer",
        b"else",
        b"enum",
        b"errdefer",
        b"error",
        b"export",
        b"extern",
        b"fn",
        b"for",
        b"if",
        b"inline",
        b"orelse",
        b"pub",
        b"return",
        b"struct",
        b"switch",
        b"test",
        b"try",
        b"union",
        b"unreachable",
        b"var",
        b"while",
    ],
    types: &[
        b"anyerror",
        b"anytype",
        b"bool",
        b"f32",
        b"f64",
        b"i16",
        b"i32",
        b"i64",
        b"i8",
        b"isize",
        b"type",
        b"u16",
        b"u32",
        b"u64",
        b"u8",
        b"usize",
        b"void",
    ],
    constants: &[b"false", b"null", b"true", b"undefined"],
    flags: DECORATOR | UPPER_TYPE,
    ..code("zig")
};

pub static STARLARK: Lang = Lang {
    aliases: &["bzl", "star", "bazel", "starlark", "buck"],
    files: &[
        "BUCK",
        "TARGETS",
        "BUILD",
        "BUILD.bazel",
        "WORKSPACE",
        "MODULE.bazel",
        "PACKAGE",
        ".buckconfig",
    ],
    line_comments: HASH_LINE,
    quotes: b"\"'",
    keywords: &[
        b"and",
        b"break",
        b"continue",
        b"def",
        b"elif",
        b"else",
        b"for",
        b"if",
        b"in",
        b"lambda",
        b"load",
        b"not",
        b"or",
        b"pass",
        b"return",
    ],
    constants: &[b"False", b"None", b"True"],
    flags: TRIPLE_QUOTES | UPPER_TYPE,
    ..code("starlark")
};

pub static DOCKERFILE: Lang = Lang {
    aliases: &["dockerfile", "containerfile"],
    files: &["Dockerfile", "Containerfile"],
    line_comments: HASH_LINE,
    quotes: b"\"'",
    keywords: &[
        b"ADD",
        b"ARG",
        b"AS",
        b"CMD",
        b"COPY",
        b"ENTRYPOINT",
        b"ENV",
        b"EXPOSE",
        b"FROM",
        b"HEALTHCHECK",
        b"LABEL",
        b"ONBUILD",
        b"RUN",
        b"SHELL",
        b"STOPSIGNAL",
        b"USER",
        b"VOLUME",
        b"WORKDIR",
    ],
    flags: DOLLAR_VAR | RAW_SINGLE_QUOTES | CASELESS,
    ..code("dockerfile")
};

pub static NIX: Lang = Lang {
    aliases: &["nix"],
    line_comments: HASH_LINE,
    block_comment: C_BLOCK,
    keywords: &[
        b"assert", b"else", b"if", b"import", b"in", b"inherit", b"let", b"or", b"rec", b"then",
        b"with",
    ],
    constants: &[b"false", b"null", b"true"],
    flags: DOLLAR_VAR,
    ..code("nix")
};

/// Every language, most commonly wanted first.
pub static ALL: &[&Lang] = &[
    &RUST,
    &MARKDOWN,
    &TOML,
    &JSON,
    &JSONL,
    &YAML,
    &SHELL,
    &PYTHON,
    &JAVASCRIPT,
    &GO,
    &C,
    &CPP,
    &JAVA,
    &MAKE,
    &STARLARK,
    &SQL,
    &LUA,
    &RUBY,
    &ZIG,
    &DOCKERFILE,
    &NIX,
    &PLAIN,
];

/// The language named `name`, by its name or any alias, ignoring case.
pub fn by_name(name: &[u8]) -> Option<&'static Lang> {
    ALL.iter().copied().find(|l| {
        l.name.as_bytes().eq_ignore_ascii_case(name)
            || l.aliases
                .iter()
                .any(|a| a.as_bytes().eq_ignore_ascii_case(name))
    })
}

/// The language for a file, from its name, then its extension, then its first line.
pub fn detect(path: Option<&Path>, head: &[u8]) -> &'static Lang {
    by_path(path).or_else(|| shebang(head)).unwrap_or(&PLAIN)
}

pub fn by_path(path: Option<&Path>) -> Option<&'static Lang> {
    path.and_then(|p| {
        let name = p.file_name()?.as_encoded_bytes();
        ALL.iter()
            .copied()
            .find(|l| l.files.iter().any(|f| f.as_bytes() == name))
            .or_else(|| by_name(p.extension()?.as_encoded_bytes()))
    })
}

/// Shared by live detection, file paging and sequential rendering.
pub const SHEBANG_LIMIT: usize = 1024;

/// The language a `#!` line asks for, looking through `env` and its flags.
fn shebang(head: &[u8]) -> Option<&'static Lang> {
    // A partial final word could still change which interpreter was named.
    let head = if head.len() >= SHEBANG_LIMIT {
        let probe = &head[..SHEBANG_LIMIT];
        &probe[..=probe.iter().rposition(u8::is_ascii_whitespace)?]
    } else {
        head
    };
    let line = head.strip_prefix(b"#!")?;
    let line = &line[..line.iter().position(|&b| b == b'\n').unwrap_or(line.len())];
    let mut words = line
        .split(u8::is_ascii_whitespace)
        .filter(|w| !w.is_empty());
    let mut program = words.next()?;
    program = program.rsplit(|&b| b == b'/').next().unwrap_or(program);
    if program == b"env" {
        program = words.find(|w| !w.starts_with(b"-"))?;
    }
    let trimmed = program
        .iter()
        .rposition(|b| !b.is_ascii_digit() && *b != b'.')
        .map_or(program, |end| &program[..=end]);
    by_name(trimmed)
}

/// Whether `word` is in the sorted list `list`.
pub fn contains(list: &[&[u8]], word: &[u8]) -> bool {
    list.binary_search(&word).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn word_lists_are_sorted_and_unique() {
        for lang in ALL {
            for (what, list) in [
                ("keywords", lang.keywords),
                ("types", lang.types),
                ("constants", lang.constants),
            ] {
                for pair in list.windows(2) {
                    assert!(
                        pair[0] < pair[1],
                        "{} {what}: {:?} before {:?}",
                        lang.name,
                        pair[0].escape_ascii().to_string(),
                        pair[1].escape_ascii().to_string()
                    );
                }
            }
        }
    }

    #[test]
    fn multiline_quotes_are_quotes() {
        for lang in ALL {
            assert!(
                lang.multiline_quotes
                    .iter()
                    .all(|q| lang.quotes.contains(q)),
                "{}",
                lang.name
            );
        }
    }

    #[test]
    fn names_are_unique_and_resolve_to_themselves() {
        for lang in ALL {
            let found = by_name(lang.name.as_bytes()).expect("every name resolves");
            assert_eq!(found.name, lang.name);
            for alias in lang.aliases {
                assert_eq!(
                    by_name(alias.as_bytes()).map(|l| l.name),
                    Some(lang.name),
                    "alias {alias}"
                );
            }
        }
    }

    #[test]
    fn by_extension() {
        let cases = [
            ("src/main.rs", "rust"),
            ("README.md", "markdown"),
            ("Cargo.toml", "toml"),
            ("x/y/z.PY", "python"),
            ("a.tsx", "javascript"),
            ("lib.h", "c"),
            ("BUCK", "starlark"),
            ("defs.bzl", "starlark"),
            ("Cargo.lock", "toml"),
            ("justfile", "make"),
            ("Dockerfile", "dockerfile"),
            ("notes", "plain"),
            ("archive.unknown", "plain"),
        ];
        for (path, want) in cases {
            assert_eq!(detect(Some(Path::new(path)), b"").name, want, "{path}");
        }
    }

    #[test]
    fn by_shebang() {
        let cases: [(&[u8], &str); 7] = [
            (b"#!/bin/sh\necho", "shell"),
            (b"#!/usr/bin/env bash", "shell"),
            (b"#!/usr/bin/env -S python3 -u\n", "python"),
            (b"#!/usr/bin/python3.12\n", "python"),
            (b"#! /usr/bin/env node", "javascript"),
            (b"#!/usr/bin/env", "plain"),
            (b"no shebang", "plain"),
        ];
        for (head, want) in cases {
            assert_eq!(detect(None, head).name, want, "{}", head.escape_ascii());
        }
    }

    #[test]
    fn unfinished_alias_at_the_probe_boundary_is_not_an_interpreter() {
        let spaces = " ".repeat(SHEBANG_LIMIT - 4);
        let data = format!("#!{spaces}pyxtra\nprint(1)");
        for head in [&data.as_bytes()[..SHEBANG_LIMIT], data.as_bytes()] {
            assert_eq!(detect(None, head).name, "plain");
        }
        let data = format!("#!/usr/bin/env -S python3 {spaces} -u\n");
        assert_eq!(detect(None, data.as_bytes()).name, "python");
    }

    #[test]
    fn name_wins_over_shebang() {
        assert_eq!(detect(Some(Path::new("x.rs")), b"#!/bin/sh").name, "rust");
    }

    #[test]
    fn membership() {
        assert!(contains(RUST.keywords, b"fn"));
        assert!(contains(RUST.keywords, b"as"));
        assert!(contains(RUST.keywords, b"yield"));
        assert!(!contains(RUST.keywords, b"fnn"));
        assert!(RUST.has(MACRO_BANG));
        assert!(!C.has(MACRO_BANG));
        assert!(SQL.has_keyword(b"select"));
        assert!(SQL.has_keyword(b"SeLeCt"));
        assert!(!SQL.has_keyword(b"selected"));
        assert!(!SQL.has_keyword(b"a_word_longer_than_any_keyword"));
        assert!(!RUST.has_keyword(b"FN"));
    }
}
