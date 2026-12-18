import type { StreamParser } from "@codemirror/language";
import type { Extension } from "@codemirror/state";

// Keep the filename index independent of the editor and its parsers. Opening a
// folder should not download CodeMirror, even when it contains source files.
function language(extensions: string, load: () => Promise<Extension>) {
  return { extensions: extensions.split(" "), load };
}

function stream(extensions: string, load: () => Promise<StreamParser<unknown>>) {
  return language(extensions, async () => {
    const [{ StreamLanguage }, parser] = await Promise.all([
      import("@codemirror/language"),
      load(),
    ]);
    return StreamLanguage.define(parser);
  });
}

const cLike = () => import("@codemirror/legacy-modes/mode/clike");
const js = () => import("@codemirror/lang-javascript");

const languages = {
  Text: language("txt text log", async () => []),
  Properties: language(
    "properties lang cfg conf",
    async () => (await import("./editor-minecraft.ts")).properties,
  ),
  INI: stream(
    "ini env editorconfig gitconfig",
    async () => (await import("@codemirror/legacy-modes/mode/properties")).properties,
  ),
  JSON: language("json mcmeta bbmodel geojson ipynb har", async () =>
    (await import("@codemirror/lang-json")).json(),
  ),
  JSONC: language("jsonc json5", async () => (await js()).javascript()),
  YAML: language("yaml yml", async () => (await import("@codemirror/lang-yaml")).yaml()),
  TOML: stream("toml", async () => (await import("@codemirror/legacy-modes/mode/toml")).toml),
  XML: language("xml svg xsd xsl xslt xhtml rss atom plist csproj fsproj vbproj pom", async () =>
    (await import("@codemirror/lang-xml")).xml(),
  ),
  Markdown: language("md mdx markdown mdown", async () =>
    (await import("@codemirror/lang-markdown")).markdown(),
  ),
  Java: language("java", async () => (await import("@codemirror/lang-java")).java()),
  Groovy: stream(
    "gradle groovy gvy",
    async () => (await import("@codemirror/legacy-modes/mode/groovy")).groovy,
  ),
  Kotlin: stream("kt kts", async () => (await cLike()).kotlin),
  Scala: stream("scala sc sbt", async () => (await cLike()).scala),
  MCFunction: language(
    "mcfunction",
    async () => (await import("./editor-minecraft.ts")).mcFunction,
  ),
  Skript: language("sk skript", async () => (await import("./editor-minecraft.ts")).skript),
  JavaScript: language("js mjs cjs es6", async () => (await js()).javascript()),
  JSX: language("jsx", async () => (await js()).javascript({ jsx: true })),
  TypeScript: language("ts mts cts", async () => (await js()).javascript({ typescript: true })),
  TSX: language("tsx", async () => (await js()).javascript({ typescript: true, jsx: true })),
  HTML: language("html htm vue svelte astro", async () =>
    (await import("@codemirror/lang-html")).html(),
  ),
  PHP: language("php phtml phpt", async () => (await import("@codemirror/lang-php")).php()),
  CSS: language("css", async () => (await import("@codemirror/lang-css")).css()),
  SCSS: stream("scss", async () => (await import("@codemirror/legacy-modes/mode/css")).sCSS),
  Less: stream("less", async () => (await import("@codemirror/legacy-modes/mode/css")).less),
  Sass: stream("sass", async () => (await import("@codemirror/legacy-modes/mode/sass")).sass),
  Pug: stream("pug jade", async () => (await import("@codemirror/legacy-modes/mode/pug")).pug),
  Python: stream(
    "py pyw py3 pyi",
    async () => (await import("@codemirror/legacy-modes/mode/python")).python,
  ),
  Cython: stream(
    "pyx pxd pxi",
    async () => (await import("@codemirror/legacy-modes/mode/python")).cython,
  ),
  Lua: stream("lua", async () => (await import("@codemirror/legacy-modes/mode/lua")).lua),
  Rust: stream("rs", async () => (await import("@codemirror/legacy-modes/mode/rust")).rust),
  Go: stream("go", async () => (await import("@codemirror/legacy-modes/mode/go")).go),
  Ruby: stream(
    "rb rake gemspec ru",
    async () => (await import("@codemirror/legacy-modes/mode/ruby")).ruby,
  ),
  C: stream("c h", async () => (await cLike()).c),
  "C++": stream("cpp cc cxx hpp hh hxx inl ino", async () => (await cLike()).cpp),
  "C#": stream("cs csx", async () => (await cLike()).csharp),
  "Objective-C": stream("m", async () => (await cLike()).objectiveC),
  "Objective-C++": stream("mm", async () => (await cLike()).objectiveCpp),
  Dart: stream("dart", async () => (await cLike()).dart),
  GLSL: stream("glsl fsh vsh vert frag geom comp tesc tese", async () => (await cLike()).shader),
  Swift: stream("swift", async () => (await import("@codemirror/legacy-modes/mode/swift")).swift),
  SQL: stream(
    "sql ddl dml",
    async () => (await import("@codemirror/legacy-modes/mode/sql")).standardSQL,
  ),
  PostgreSQL: stream(
    "pgsql",
    async () => (await import("@codemirror/legacy-modes/mode/sql")).pgSQL,
  ),
  MySQL: stream("mysql", async () => (await import("@codemirror/legacy-modes/mode/sql")).mySQL),
  PowerShell: stream(
    "ps1 psm1 psd1",
    async () => (await import("@codemirror/legacy-modes/mode/powershell")).powerShell,
  ),
  Shell: stream(
    "sh bash bashrc bash_profile zsh zshrc ksh profile",
    async () => (await import("@codemirror/legacy-modes/mode/shell")).shell,
  ),
  Batch: language("bat cmd", async () => (await import("./editor-scripts.ts")).batch),
  Makefile: language("mk mak", async () => (await import("./editor-scripts.ts")).makefile),
  Gitignore: language(
    "gitignore dockerignore",
    async () => (await import("./editor-scripts.ts")).gitignore,
  ),
  Gitattributes: language(
    "gitattributes",
    async () => (await import("./editor-scripts.ts")).gitattributes,
  ),
  Dockerfile: stream(
    "dockerfile containerfile",
    async () => (await import("@codemirror/legacy-modes/mode/dockerfile")).dockerFile,
  ),
  CMake: stream("cmake", async () => (await import("@codemirror/legacy-modes/mode/cmake")).cmake),
  Diff: stream("patch diff", async () => (await import("@codemirror/legacy-modes/mode/diff")).diff),
  HTTP: stream("http rest", async () => (await import("@codemirror/legacy-modes/mode/http")).http),
  Nginx: stream("nginx", async () => (await import("@codemirror/legacy-modes/mode/nginx")).nginx),
  Protobuf: stream(
    "proto",
    async () => (await import("@codemirror/legacy-modes/mode/protobuf")).protobuf,
  ),
  "Visual Basic": stream(
    "vb vba",
    async () => (await import("@codemirror/legacy-modes/mode/vb")).vb,
  ),
  VBScript: stream(
    "vbs",
    async () => (await import("@codemirror/legacy-modes/mode/vbscript")).vbScript,
  ),
  "F#": stream(
    "fs fsx fsi",
    async () => (await import("@codemirror/legacy-modes/mode/mllike")).fSharp,
  ),
  OCaml: stream("ml mli", async () => (await import("@codemirror/legacy-modes/mode/mllike")).oCaml),
  Haskell: stream(
    "hs lhs",
    async () => (await import("@codemirror/legacy-modes/mode/haskell")).haskell,
  ),
  Clojure: stream(
    "clj cljc cljs edn",
    async () => (await import("@codemirror/legacy-modes/mode/clojure")).clojure,
  ),
  Erlang: stream(
    "erl hrl",
    async () => (await import("@codemirror/legacy-modes/mode/erlang")).erlang,
  ),
  Perl: stream("pl pm", async () => (await import("@codemirror/legacy-modes/mode/perl")).perl),
  R: stream("r rscript", async () => (await import("@codemirror/legacy-modes/mode/r")).r),
  Julia: stream("jl", async () => (await import("@codemirror/legacy-modes/mode/julia")).julia),
  Pascal: stream(
    "pas pp dpr",
    async () => (await import("@codemirror/legacy-modes/mode/pascal")).pascal,
  ),
  LaTeX: stream(
    "tex sty cls",
    async () => (await import("@codemirror/legacy-modes/mode/stex")).stex,
  ),
  CoffeeScript: stream(
    "coffee",
    async () => (await import("@codemirror/legacy-modes/mode/coffeescript")).coffeeScript,
  ),
  Jinja: stream(
    "jinja jinja2 j2",
    async () => (await import("@codemirror/legacy-modes/mode/jinja2")).jinja2,
  ),
  Gherkin: stream(
    "feature",
    async () => (await import("@codemirror/legacy-modes/mode/gherkin")).gherkin,
  ),
};

export type EditorLanguage = keyof typeof languages;
export const languageNames = (Object.keys(languages) as EditorLanguage[]).sort((a, b) =>
  a.localeCompare(b, "en"),
);
const extensions = new Map<string, EditorLanguage>();
for (const name of languageNames) {
  for (const ext of languages[name].extensions) extensions.set(ext, name);
}

export function editorLanguage(path: string): EditorLanguage {
  const name = path
    .slice(Math.max(path.lastIndexOf("/"), path.lastIndexOf("\\")) + 1)
    .toLowerCase();
  if (name === "cmakelists.txt") return "CMake";
  if (name === "makefile" || name === "gnumakefile") return "Makefile";
  if (name === "nginx.conf") return "Nginx";
  if (name === "gemfile" || name === "rakefile") return "Ruby";
  if (name === "jenkinsfile") return "Groovy";
  if (/^(dockerfile|containerfile)(\.|$)/.test(name)) return "Dockerfile";
  if (/^\.env(\.|$)/.test(name)) return "INI";
  const dot = name.lastIndexOf(".");
  return dot < 0 ? "Text" : (extensions.get(name.slice(dot + 1)) ?? "Text");
}

export function loadEditorLanguage(name: EditorLanguage) {
  return languages[name].load();
}
