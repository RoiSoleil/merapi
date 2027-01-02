use crate::catalog::MessageKey;

pub const INVALID_FLAG: MessageKey = MessageKey {
    code: "M0001",
    merapi: "unknown option `{0}`",
    javac: "invalid flag: {0}",
    ecj: "Unrecognized option : {0}",
    raw: "",
};

pub const NO_SOURCE_FILES: MessageKey = MessageKey {
    code: "M0002",
    merapi: "no source files to compile",
    javac: "no source files",
    ecj: "no source files",
    raw: "compiler.err.no.source.files",
};

pub const NO_SOURCE_FILES_CLASSES: MessageKey = MessageKey {
    code: "M10000",
    merapi: "no source files or class names",
    javac: "no source files or class names",
    ecj: "no source files or class names",
    raw: "compiler.err.no.source.files.classes",
};

pub const FILE_NOT_FOUND: MessageKey = MessageKey {
    code: "M0003",
    merapi: "source file `{0}` not found",
    javac: "file not found: {0}",
    ecj: "File {0} is missing",
    raw: "",
};

pub const ERROR_READING_FILE: MessageKey = MessageKey {
    code: "M0005",
    merapi: "cannot read `{0}`: {1}",
    javac: "error reading {0}; {1}",
    ecj: "Problem reading {0}: {1}",
    raw: "compiler.err.error.reading.file: {0}, {1}",
};

pub const UNSUPPORTED_ENCODING: MessageKey = MessageKey {
    code: "M0006",
    merapi: "unsupported encoding `{0}`",
    javac: "unsupported encoding: {0}",
    ecj: "unsupported encoding: {0}",
    raw: "compiler.err.unsupported.encoding: {0}",
};

pub const UNMAPPABLE_CHARACTER: MessageKey = MessageKey {
    code: "M0007",
    merapi: "`{1}` cannot decode byte 0x{0} in `{2}`",
    javac: "unmappable character (0x{0}) for encoding {1}",
    ecj: "unmappable character (0x{0}) for encoding {1}",
    raw: "compiler.err.illegal.char.for.encoding: {0}, {1}",
};

pub const REQUIRES_ARGUMENT: MessageKey = MessageKey {
    code: "M0008",
    merapi: "option `{0}` requires a value",
    javac: "{0} requires an argument",
    ecj: "Missing argument to {0}",
    raw: "",
};

pub const EMPTY_PROCESSOR_OPTION: MessageKey = MessageKey {
    code: "M0024",
    merapi: "`-A` requires a value: use `-Akey` or `-Akey=value`",
    javac: "-A requires an argument; use '-Akey' or '-Akey=value'",
    ecj: "-A requires an argument; use '-Akey' or '-Akey=value'",
    raw: "",
};

pub const INVALID_PROCESSOR_OPTION: MessageKey = MessageKey {
    code: "M0025",
    merapi: "the key of the processor option `{0}` is not made of identifiers separated by dots",
    javac: "key in annotation processor option '{0}' is not a dot-separated sequence of identifiers",
    ecj: "key in annotation processor option '{0}' is not a dot-separated sequence of identifiers",
    raw: "",
};

pub const UNMATCHED_QUOTE: MessageKey = MessageKey {
    code: "M0009",
    merapi: "unmatched quote in environment variable `{0}`",
    javac: "unmatched quote in environment variable {0}",
    ecj: "unmatched quote in environment variable {0}",
    raw: "",
};

pub const CLASS_NAMES_WITHOUT_PROCESSING: MessageKey = MessageKey {
    code: "M0010",
    merapi: "class names ({0}) are only accepted with annotation processing; source files must end in `.java`",
    javac: "Class names, '{0}', are only accepted if annotation processing is explicitly requested",
    ecj: "Class names, '{0}', are only accepted if annotation processing is explicitly requested",
    raw: "compiler.err.proc.no.explicit.annotation.processing.requested: {0}",
};

pub const INVALID_MODE: MessageKey = MessageKey {
    code: "M0004",
    merapi: "unknown mode `{0}`, expected `merapi`, `javac` or `ecj`",
    javac: "invalid flag: --mode={0}",
    ecj: "Unrecognized option : --mode={0}",
    raw: "",
};

pub const NOT_IMPLEMENTED: MessageKey = MessageKey {
    code: "M9999",
    merapi: "{0} is not implemented yet",
    javac: "{0} is not implemented yet",
    ecj: "{0} is not implemented yet",
    raw: "",
};

pub const NO_JAVA_LANG: MessageKey = MessageKey {
    code: "M0018",
    merapi: "cannot find package `java.lang` in the platform classes",
    javac: "Unable to find package java.lang in platform classes",
    ecj: "Unable to find package java.lang in platform classes",
    raw: "compiler.err.no.java.lang",
};

pub const BAD_CLASS_FILE: MessageKey = MessageKey {
    code: "M0019",
    merapi: "cannot access `{0}`: bad class file `{1}`: {2}",
    javac: "cannot access {0}\n  bad class file: {1}\n    {2}\n    Please remove or make sure it appears in the correct subdirectory of the classpath.",
    ecj: "cannot access {0}\n  bad class file: {1}\n    {2}",
    raw: "compiler.err.proc.cant.access.1: {0}, (compiler.misc.bad.class.file.header: {1}, {2})",
};

pub const BIG_MAJOR_VERSION: MessageKey = MessageKey {
    code: "M0021",
    merapi: "{0}: major version {1} is newer than {2}, the highest major version this compiler supports",
    javac: "{0}: major version {1} is newer than {2}, the highest major version supported by this compiler.\n  It is recommended that the compiler be upgraded.",
    ecj: "{0}: major version {1} is newer than {2}, the highest major version supported by this compiler.",
    raw: "compiler.warn.big.major.version: {0:file}, {1}, {2}",
};

pub const PREVIEW_DISABLED_CLASSFILE: MessageKey = MessageKey {
    code: "M0022",
    merapi: "class file for {0} uses preview features of Java SE {1}: use `--enable-preview` to load it",
    javac: "class file for {0} uses preview features of Java SE {1}.\n  (use --enable-preview to allow loading of class files which contain preview features)",
    ecj: "class file for {0} uses preview features of Java SE {1}.",
    raw: "compiler.err.preview.feature.disabled.classfile: {0:file}, {1}",
};

pub const PREVIEW_FEATURE_USE_CLASSFILE: MessageKey = MessageKey {
    code: "M0023",
    merapi: "class file for {0} uses preview features of Java SE {1}",
    javac: "class file for {0} uses preview features of Java SE {1}.",
    ecj: "class file for {0} uses preview features of Java SE {1}.",
    raw: "compiler.warn.preview.feature.use.classfile: {0:file}, {1}",
};

pub const INVALID_UTF8_IN_CLASSFILE: MessageKey = MessageKey {
    code: "M0026",
    merapi: "{0}: classfile contains invalid UTF-8: bad UTF-8 byte sequence at {1}",
    javac: "{0}: classfile contains invalid UTF-8: bad UTF-8 byte sequence at {1}",
    ecj: "{0}: classfile contains invalid UTF-8: bad UTF-8 byte sequence at {1}",
    raw: "compiler.warn.invalid.utf8.in.classfile: {0:file}, (compiler.misc.bad.utf8.byte.sequence.at: {1})",
};

pub const BAD_SOURCE_NO_MODULE: MessageKey = MessageKey {
    code: "M0020",
    merapi: "cannot access `{0}`: bad source file `{1}` does not contain a module declaration",
    javac: "cannot access {0}\n  bad source file: {1}\n    file does not contain module declaration\n    Please remove or make sure it appears in the correct subdirectory of the sourcepath.",
    ecj: "cannot access {0}\n  bad source file: {1}\n    file does not contain module declaration",
    raw: "compiler.err.proc.cant.access.1: {0}, (compiler.misc.bad.source.file.header: {1}, (compiler.misc.file.does.not.contain.module))",
};

pub const NO_JDK: MessageKey = MessageKey {
    code: "M0011",
    merapi: "cannot find a JDK: set JAVA_HOME or put `java` on the PATH",
    javac: "cannot find a JDK: set JAVA_HOME or put java on the PATH",
    ecj: "cannot find a JDK: set JAVA_HOME or put java on the PATH",
    raw: "",
};

pub const RELEASE_NOT_SUPPORTED: MessageKey = MessageKey {
    code: "M0012",
    merapi: "release `{0}` is not supported by the JDK at `{1}`",
    javac: "release version {0} not supported",
    ecj: "Invalid value for --release argument:{0}",
    raw: "",
};

pub const CANT_WRITE: MessageKey = MessageKey {
    code: "M0013",
    merapi: "cannot write `{0}`: {1}",
    javac: "error while writing {0}: {1}",
    ecj: "Problem writing {0}: {1}",
    raw: "compiler.err.class.cant.write: {0}, {1}",
};

pub const BAD_VALUE_FOR_OPTION: MessageKey = MessageKey {
    code: "M0015",
    merapi: "bad value `{1}` for option `{0}`",
    javac: "bad value for {0} option: '{1}'",
    ecj: "Invalid value for {0} argument: {1}",
    raw: "compiler.err.bad.value.for.option: {0}, {1}",
};

pub const NO_VALUE_FOR_OPTION: MessageKey = MessageKey {
    code: "M0016",
    merapi: "option `{0}` requires a value",
    javac: "no value for {0} option",
    ecj: "Missing argument to {0}",
    raw: "compiler.err.no.value.for.option: {0}",
};

pub const BAD_SOURCE_FILE: MessageKey = MessageKey {
    code: "M0017",
    merapi: "cannot access `{0}`: bad source file `{1}` does not contain class `{2}`",
    javac: "cannot access {0}\n  bad source file: {1}\n    file does not contain class {2}\n    Please remove or make sure it appears in the correct subdirectory of the sourcepath.",
    ecj: "The type {2} cannot be resolved: {1} does not contain it",
    raw: "compiler.err.proc.cant.access.1: {0}, (compiler.misc.bad.source.file.header: {1}, (compiler.misc.file.doesnt.contain.class: {2}))",
};

pub const CODEGEN_FAILED: MessageKey = MessageKey {
    code: "M0014",
    merapi: "cannot generate `{0}`: {1}",
    javac: "error while generating class {0}: {1}",
    ecj: "Problem generating {0}: {1}",
    raw: "",
};

pub const RELEASE_OPTION_CONFLICT: MessageKey = MessageKey {
    code: "M0100",
    merapi: "option `{0}` cannot be used together with `--release`",
    javac: "option {0} cannot be used together with --release",
    ecj: "option {0} is not supported when --release is used",
    raw: "",
};

pub const INVALID_SOURCE: MessageKey = MessageKey {
    code: "M0101",
    merapi: "invalid source release `{0}`",
    javac: "invalid source release: {0}",
    ecj: "source level should be in '1.1'...'1.8','9'...: {0}",
    raw: "",
};

pub const INVALID_TARGET: MessageKey = MessageKey {
    code: "M0102",
    merapi: "invalid target release `{0}`",
    javac: "invalid target release: {0}",
    ecj: "target level should be in '1.1'...'1.8','9'...: {0}",
    raw: "",
};

pub const SOURCE_TARGET_CONFLICT: MessageKey = MessageKey {
    code: "M0103",
    merapi: "target release {1} is too old for source release {0} (use `--release {1}` to compile for JDK {1})",
    javac: "specified target release {1} is too old for the specified source release {0}\n  --release {1} is recommended when compiling code to run on JDK {1}",
    ecj: "Target level '{1}' is incompatible with source level '{0}'",
    raw: "compiler.err.source.target.conflict: {0}, {1}",
};

pub const TARGET_DEFAULT_SOURCE_CONFLICT: MessageKey = MessageKey {
    code: "M0104",
    merapi: "target release {1} is too old for the default source release {0} (use `--release {1}` to compile for JDK {1})",
    javac: "specified target release {1} is too old for the default source release {0}\n  --release {1} is recommended when compiling code to run on JDK {1}",
    ecj: "Target level '{1}' is incompatible with source level '{0}'",
    raw: "compiler.err.target.default.source.conflict: {0}, {1}",
};

pub const OPTION_REMOVED_SOURCE: MessageKey = MessageKey {
    code: "M0105",
    merapi: "source option {0} is no longer supported, use {1} or later",
    javac: "Source option {0} is no longer supported. Use {1} or later.",
    ecj: "Source option {0} is no longer supported. Use {1} or later.",
    raw: "compiler.err.option.removed.source: {0}, {1}",
};

pub const OPTION_REMOVED_TARGET: MessageKey = MessageKey {
    code: "M0106",
    merapi: "target option {0} is no longer supported, use {1} or later",
    javac: "Target option {0} is no longer supported. Use {1} or later.",
    ecj: "Target option {0} is no longer supported. Use {1} or later.",
    raw: "compiler.err.option.removed.target: {0}, {1}",
};

pub const OPTION_OBSOLETE_SOURCE: MessageKey = MessageKey {
    code: "M0107",
    merapi: "source value {0} is obsolete and will be removed in a future release",
    javac: "source value {0} is obsolete and will be removed in a future release",
    ecj: "source value {0} is obsolete and will be removed in a future release",
    raw: "compiler.warn.option.obsolete.source: {0}",
};

pub const OPTION_OBSOLETE_TARGET: MessageKey = MessageKey {
    code: "M0108",
    merapi: "target value {0} is obsolete and will be removed in a future release",
    javac: "target value {0} is obsolete and will be removed in a future release",
    ecj: "target value {0} is obsolete and will be removed in a future release",
    raw: "compiler.warn.option.obsolete.target: {0}",
};

pub const OPTION_OBSOLETE_SUPPRESSION: MessageKey = MessageKey {
    code: "M0109",
    merapi: "to suppress warnings about obsolete options, use `-Xlint:-options`",
    javac: "To suppress warnings about obsolete options, use -Xlint:-options.",
    ecj: "To suppress warnings about obsolete options, use -Xlint:-options.",
    raw: "compiler.warn.option.obsolete.suppression",
};

pub const SOURCE_NO_BOOTCLASSPATH: MessageKey = MessageKey {
    code: "M0110",
    merapi: "bootstrap class path is not set in conjunction with -source {0}: class files may not run on JDK {1}, use `--release {0}`",
    javac: "bootstrap class path is not set in conjunction with -source {0}\n  not setting the bootstrap class path may lead to class files that cannot run on JDK {1}\n    --release {0} is recommended instead of -source {0}{2} because it sets the bootstrap class path automatically",
    ecj: "bootstrap class path is not set in conjunction with -source {0}",
    raw: "compiler.warn.source.no.bootclasspath: {0}, {3}",
};

pub const SOURCE_NO_BOOTCLASSPATH_LEGACY: MessageKey = MessageKey {
    code: "M0110",
    merapi: "bootstrap class path is not set in conjunction with -source {0}: class files may not run on JDK {1}, use `--release {0}`",
    javac: "bootstrap class path not set in conjunction with -source {0}",
    ecj: "bootstrap class path is not set in conjunction with -source {0}",
    raw: "compiler.warn.source.no.bootclasspath: {0}",
};

pub const SOURCE_NO_SYSTEM_MODULES_PATH: MessageKey = MessageKey {
    code: "M0111",
    merapi: "location of system modules is not set in conjunction with -source {0}: class files may not run on JDK {1}, use `--release {0}`",
    javac: "location of system modules is not set in conjunction with -source {0}\n  not setting the location of system modules may lead to class files that cannot run on JDK {1}\n    --release {0} is recommended instead of -source {0}{2} because it sets the location of system modules automatically",
    ecj: "location of system modules is not set in conjunction with -source {0}",
    raw: "compiler.warn.source.no.system.modules.path: {0}, {3}",
};

pub const SOURCE_NO_SYSTEM_MODULES_PATH_LEGACY: MessageKey = MessageKey {
    code: "M0111",
    merapi: "location of system modules is not set in conjunction with -source {0}: class files may not run on JDK {1}, use `--release {0}`",
    javac: "system modules path not set in conjunction with -source {0}",
    ecj: "location of system modules is not set in conjunction with -source {0}",
    raw: "compiler.warn.source.no.system.modules.path: {0}",
};

pub const FILE_NOT_DIRECTORY: MessageKey = MessageKey {
    code: "M4640",
    merapi: "not a directory: {0}",
    javac: "not a directory: {0}",
    ecj: "file : {0} is not a directory",
    raw: "compiler.err.file.not.directory: {0}",
};

pub const INVALID_PROFILE: MessageKey = MessageKey {
    code: "M4641",
    merapi: "invalid profile: {0}",
    javac: "invalid profile: {0}",
    ecj: "invalid profile: {0}",
    raw: "compiler.err.invalid.profile: {0}",
};

pub const OPTION_NOT_ALLOWED_WITH_TARGET: MessageKey = MessageKey {
    code: "M0112",
    merapi: "option `{0}` is not allowed with target {1}",
    javac: "option {0} not allowed with target {1}",
    ecj: "option {0} not allowed with target {1}",
    raw: "compiler.err.option.not.allowed.with.target: {0}, {1}",
};

pub const SOURCEPATH_MODULESOURCEPATH_CONFLICT: MessageKey = MessageKey {
    code: "M0113",
    merapi: "`--source-path` and `--module-source-path` cannot be used together",
    javac: "cannot specify both --source-path and --module-source-path",
    ecj: "cannot specify both --source-path and --module-source-path",
    raw: "compiler.err.sourcepath.modulesourcepath.conflict",
};

pub const NO_OUTPUT_DIR: MessageKey = MessageKey {
    code: "M0114",
    merapi: "an output directory (`-d`) is required with `--module-source-path`",
    javac: "no class output directory specified",
    ecj: "destination path must be provided with module source path",
    raw: "compiler.err.no.output.dir",
};

pub const MULTI_MODULE_OUTDIR_CANNOT_BE_EXPLODED_MODULE: MessageKey = MessageKey {
    code: "M0190",
    merapi: "in multi-module mode, the output directory cannot be an exploded module: {0}",
    javac: "in multi-module mode, the output directory cannot be an exploded module: {0}",
    ecj: "in multi-module mode, the output directory cannot be an exploded module: {0}",
    raw: "compiler.err.multi-module.outdir.cannot.be.exploded.module: {0}",
};

pub const OUTDIR_IS_IN_EXPLODED_MODULE: MessageKey = MessageKey {
    code: "M0191",
    merapi: "the output directory is within an exploded module: {0}",
    javac: "the output directory is within an exploded module: {0}",
    ecj: "the output directory is within an exploded module: {0}",
    raw: "compiler.warn.outdir.is.in.exploded.module: {0}",
};

pub const BAD_NAME_FOR_OPTION: MessageKey = MessageKey {
    code: "M0115",
    merapi: "bad name `{1}` in the value of option `{0}`",
    javac: "bad name in value for {0} option: '{1}'",
    ecj: "bad name in value for {0} option: '{1}'",
    raw: "compiler.err.bad.name.for.option: {0}, {1}",
};

pub const WARN_BAD_NAME_FOR_OPTION: MessageKey = MessageKey {
    code: "M4763",
    merapi: "bad name `{1}` in the value of option `{0}`",
    javac: "bad name in value for {0} option: '{1}'",
    ecj: "bad name in value for {0} option: '{1}'",
    raw: "compiler.warn.bad.name.for.option: {0}, {1}",
};

pub const ADD_EXPORTS_WITH_RELEASE: MessageKey = MessageKey {
    code: "M0116",
    merapi: "a package of system module `{0}` cannot be exported with `--release`",
    javac: "exporting a package from system module {0} is not allowed with --release",
    ecj: "exporting a package from system module {0} is not allowed with --release",
    raw: "compiler.err.add.exports.with.release: {0}",
};

pub const ADD_READS_WITH_RELEASE: MessageKey = MessageKey {
    code: "M0117",
    merapi: "read edges cannot be added to system module `{0}` with `--release`",
    javac: "adding read edges for system module {0} is not allowed with --release",
    ecj: "adding read edges for system module {0} is not allowed with --release",
    raw: "compiler.err.add.reads.with.release: {0}",
};

pub const MODULE_OPTION_NOT_FOUND: MessageKey = MessageKey {
    code: "M0119",
    merapi: "module `{0}` not found",
    javac: "module not found: {0}",
    ecj: "module not found: {0}",
    raw: "compiler.err.module.not.found: {0}",
};

pub const ADDOPENS_IGNORED: MessageKey = MessageKey {
    code: "M0120",
    merapi: "`--add-opens` has no effect at compile time",
    javac: "--add-opens has no effect at compile time",
    ecj: "--add-opens has no effect at compile time",
    raw: "compiler.warn.addopens.ignored",
};

pub const MODULE_FOR_OPTION_NOT_FOUND: MessageKey = MessageKey {
    code: "M0121",
    merapi: "module `{1}` given to option `{0}` not found",
    javac: "module name in {0} option not found: {1}",
    ecj: "module name in {0} option not found: {1}",
    raw: "compiler.warn.module.for.option.not.found: {0}, {1}",
};

pub const OUTPUT_DIR_REQUIRED_WITH_MODULE: MessageKey = MessageKey {
    code: "M0122",
    merapi: "an output directory (`-d`) is required with `-m`",
    javac: "class output directory must be specified if -m option is used",
    ecj: "class output directory must be specified if -m option is used",
    raw: "compiler.err.output.dir.must.be.specified.with.dash.m.option",
};

pub const MODULE_SOURCE_PATH_REQUIRED_WITH_MODULE: MessageKey = MessageKey {
    code: "M0123",
    merapi: "`--module-source-path` is required with `-m`",
    javac: "module source path must be specified if -m option is used",
    ecj: "module source path must be specified if -m option is used",
    raw: "compiler.err.modulesourcepath.must.be.specified.with.dash.m.option",
};

pub const MODULE_NOT_FOUND_IN_MODULE_SOURCE_PATH: MessageKey = MessageKey {
    code: "M0124",
    merapi: "module `{0}` not found in the module source path",
    javac: "module {0} not found in module source path",
    ecj: "module {0} not found in module source path",
    raw: "compiler.err.module.not.found.in.module.source.path: {0}",
};

pub const SOURCE_TARGET_CONFLICT_LEGACY: MessageKey = MessageKey {
    code: "M0125",
    merapi: "source release {0} requires target release {1}",
    javac: "source release {0} requires target release {1}",
    ecj: "Target level '{1}' is incompatible with source level '{0}'",
    raw: "compiler.warn.source.target.conflict: {0}, {1}",
};

pub const TARGET_DEFAULT_SOURCE_CONFLICT_LEGACY: MessageKey = MessageKey {
    code: "M0126",
    merapi: "target release {0} conflicts with default source release {1}",
    javac: "target release {0} conflicts with default source release {1}",
    ecj: "Target level '{0}' is incompatible with source level '{1}'",
    raw: "compiler.warn.target.default.source.conflict: {0}, {1}",
};

pub const REPEATED_VALUE_FOR_PATCH_MODULE: MessageKey = MessageKey {
    code: "M0127",
    merapi: "`--patch-module` is given more than once for module `{0}`",
    javac: "--patch-module specified more than once for module {0}",
    ecj: "--patch-module specified more than once for module {0}",
    raw: "compiler.err.repeated.value.for.patch.module: {0}",
};

pub const REPEATED_VALUE_FOR_MODULE_SOURCE_PATH: MessageKey = MessageKey {
    code: "M0128",
    merapi: "`--module-source-path` is given more than once for module `{0}`",
    javac: "--module-source-path specified more than once for module {0}",
    ecj: "--module-source-path specified more than once for module {0}",
    raw: "compiler.err.repeated.value.for.module.source.path: {0}",
};

pub const MULTIPLE_VALUES_FOR_MODULE_SOURCE_PATH: MessageKey = MessageKey {
    code: "M0129",
    merapi: "`--module-source-path` is given more than once with a pattern",
    javac: "--module-source-path specified more than once with a pattern argument",
    ecj: "--module-source-path specified more than once with a pattern argument",
    raw: "compiler.err.multiple.values.for.module.source.path",
};

pub const ILLEGAL_ARGUMENT_FOR_OPTION: MessageKey = MessageKey {
    code: "M0130",
    merapi: "illegal argument for `{0}`: {1}",
    javac: "illegal argument for {0}: {1}",
    ecj: "illegal argument for {0}: {1}",
    raw: "compiler.err.illegal.argument.for.option: {0}, {1}",
};

pub const CANT_GET_MODULE_NAME_FOR_JAR: MessageKey = MessageKey {
    code: "M0131",
    merapi: "cannot determine the module name of `{0}`",
    javac: "cannot determine module name for {0}",
    ecj: "cannot determine module name for {0}",
    raw: "compiler.err.locn.cant.get.module.name.for.jar: {0}",
};

pub const CANT_READ_MODULE_FILE: MessageKey = MessageKey {
    code: "M4750",
    merapi: "cannot read file {0}",
    javac: "cannot read file {0}",
    ecj: "cannot read file {0}",
    raw: "compiler.err.locn.cant.read.file: {0}",
};

pub const BAD_MODULE_INFO: MessageKey = MessageKey {
    code: "M0138",
    merapi: "bad module-info in {0}",
    javac: "problem reading module-info.class in {0}",
    ecj: "bad module-info in {0}",
    raw: "compiler.err.locn.bad.module-info: {0}",
};

pub const DUPLICATE_MODULE_ON_PATH: MessageKey = MessageKey {
    code: "M0139",
    merapi: "duplicate module on module path: {0}",
    javac: "duplicate module on application module path\n  module in {0}",
    ecj: "duplicate module on module path: {0}",
    raw: "compiler.err.duplicate.module.on.path: (compiler.misc.locn.module_path), {0}",
};

pub const DUPLICATE_MODULE_ON_UPGRADE_PATH: MessageKey = MessageKey {
    code: "M4764",
    merapi: "duplicate module on upgrade module path: {0}",
    javac: "duplicate module on upgrade module path\n  module in {0}",
    ecj: "duplicate module on upgrade module path: {0}",
    raw: "compiler.err.duplicate.module.on.path: (compiler.misc.locn.upgrade_module_path), {0}",
};

pub const HOST_MESSAGE: MessageKey = MessageKey {
    code: "M0133",
    merapi: "{0}",
    javac: "{0}",
    ecj: "{0}",
    raw: "{0}",
};

pub const IMPLICIT_PROCESSING: MessageKey = MessageKey {
    code: "M0137",
    merapi: "annotation processing is enabled because one or more processors were found on the class path\n  (JDK 21 and 22 default; use -proc:full to keep it, -proc:none to disable it,\n  -Xlint:-options to silence this note)",
    javac: "Annotation processing is enabled because one or more processors were found\n  on the class path. A future release of javac may disable annotation processing\n  unless at least one processor is specified by name (-processor), or a search\n  path is specified (--processor-path, --processor-module-path), or annotation\n  processing is enabled explicitly (-proc:only, -proc:full).\n  Use -Xlint:-options to suppress this message.\n  Use -proc:none to disable annotation processing.",
    ecj: "Annotation processing is enabled because one or more processors were found\n  on the class path. A future release of javac may disable annotation processing\n  unless at least one processor is specified by name (-processor), or a search\n  path is specified (--processor-path, --processor-module-path), or annotation\n  processing is enabled explicitly (-proc:only, -proc:full).\n  Use -Xlint:-options to suppress this message.\n  Use -proc:none to disable annotation processing.",
    raw: "compiler.note.implicit.annotation.processing",
};

pub const PROC_ONLY_NO_PROCESSORS: MessageKey = MessageKey {
    code: "M0136",
    merapi: "annotation processing without compilation requested (`-proc:only`) but no processors were found",
    javac: "Annotation processing without compilation requested but no processors were found.",
    ecj: "Annotation processing without compilation requested but no processors were found.",
    raw: "compiler.warn.proc.proc-only.requested.no.procs",
};

pub const JVM_UNAVAILABLE: MessageKey = MessageKey {
    code: "M0134",
    merapi: "cannot run annotation processors or plug-ins: {0}",
    javac: "cannot run annotation processors or plug-ins: {0}",
    ecj: "cannot run annotation processors or plug-ins: {0}",
    raw: "",
};

pub const JAVAC_FALLBACK: MessageKey = MessageKey {
    code: "M0135",
    merapi: "the changes annotation processors made to `{0}` cannot be compiled by Merapi ({1}); javac compiles the sources instead",
    javac: "the changes annotation processors made to {0} cannot be compiled by Merapi ({1}); javac compiles the sources instead",
    ecj: "the changes annotation processors made to {0} cannot be compiled by Merapi ({1}); javac compiles the sources instead",
    raw: "",
};

pub const ERROR_WRITING_FILE: MessageKey = MessageKey {
    code: "M0404",
    merapi: "cannot write `{0}`: {1}",
    javac: "error writing {0}; {1}",
    ecj: "error writing {0}; {1}",
    raw: "compiler.err.error.writing.file: {0}, {1}",
};

pub const NATIVE_HEADER_COLLISION: MessageKey = MessageKey {
    code: "M0405",
    merapi: "cannot write the native header of `{0}`: header file collision between {1} and {2} (both generate {3})",
    javac: "error while writing {0}: native header file collision between {1} and {2} (both generate {3})",
    ecj: "error while writing {0}: native header file collision between {1} and {2} (both generate {3})",
    raw: "",
};

pub const WARNINGS_AND_WERROR: MessageKey = MessageKey {
    code: "M0401",
    merapi: "warnings found and `-Werror` specified",
    javac: "warnings found and -Werror specified",
    ecj: "warnings found and -Werror specified",
    raw: "compiler.err.warnings.and.werror",
};

pub const COUNT_ERROR_RECOMPILE: MessageKey = MessageKey {
    code: "M0402",
    merapi: "only showing the first {0} errors, of {1} total; use -Xmaxerrs if you would like to see more",
    javac: "only showing the first {0} errors, of {1} total; use -Xmaxerrs if you would like to see more",
    ecj: "only showing the first {0} errors, of {1} total; use -Xmaxerrs if you would like to see more",
    raw: "",
};

pub const COUNT_WARN_RECOMPILE: MessageKey = MessageKey {
    code: "M0403",
    merapi: "only showing the first {0} warnings, of {1} total; use -Xmaxwarns if you would like to see more",
    javac: "only showing the first {0} warnings, of {1} total; use -Xmaxwarns if you would like to see more",
    ecj: "only showing the first {0} warnings, of {1} total; use -Xmaxwarns if you would like to see more",
    raw: "",
};

pub const NOT_A_FILE: MessageKey = MessageKey {
    code: "M4642",
    merapi: "not a file: {0}",
    javac: "not a file: {0}",
    ecj: "not a file: {0}",
    raw: "compiler.err.file.not.file: {0}",
};

pub const OPTION_TOO_MANY: MessageKey = MessageKey {
    code: "M4643",
    merapi: "option {0} can only be specified once",
    javac: "option {0} can only be specified once",
    ecj: "option {0} can only be specified once",
    raw: "compiler.err.option.too.many: {0}",
};

pub const PROFILE_BOOTCLASSPATH_CONFLICT: MessageKey = MessageKey {
    code: "M4644",
    merapi: "profile and bootclasspath options cannot be used together",
    javac: "profile and bootclasspath options cannot be used together",
    ecj: "profile and bootclasspath options cannot be used together",
    raw: "compiler.err.profile.bootclasspath.conflict",
};
