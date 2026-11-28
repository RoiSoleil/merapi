use crate::catalog::MessageKey;

pub const INVALID_FLAG: MessageKey = MessageKey {
    code: "M0001",
    merapi: "unknown option `{0}`",
    javac: "invalid flag: {0}",
    ecj: "Unrecognized option : {0}",
};

pub const NO_SOURCE_FILES: MessageKey = MessageKey {
    code: "M0002",
    merapi: "no source files to compile",
    javac: "no source files",
    ecj: "no source files",
};

pub const FILE_NOT_FOUND: MessageKey = MessageKey {
    code: "M0003",
    merapi: "source file `{0}` not found",
    javac: "file not found: {0}",
    ecj: "File {0} is missing",
};

pub const ERROR_READING_FILE: MessageKey = MessageKey {
    code: "M0005",
    merapi: "cannot read `{0}`: {1}",
    javac: "error reading {0}; {1}",
    ecj: "Problem reading {0}: {1}",
};

pub const UNSUPPORTED_ENCODING: MessageKey = MessageKey {
    code: "M0006",
    merapi: "unsupported encoding `{0}`",
    javac: "unsupported encoding: {0}",
    ecj: "unsupported encoding: {0}",
};

pub const UNMAPPABLE_CHARACTER: MessageKey = MessageKey {
    code: "M0007",
    merapi: "`{1}` cannot decode byte 0x{0} in `{2}`",
    javac: "unmappable character (0x{0}) for encoding {1}",
    ecj: "unmappable character (0x{0}) for encoding {1}",
};

pub const REQUIRES_ARGUMENT: MessageKey = MessageKey {
    code: "M0008",
    merapi: "option `{0}` requires a value",
    javac: "{0} requires an argument",
    ecj: "Missing argument to {0}",
};

pub const UNMATCHED_QUOTE: MessageKey = MessageKey {
    code: "M0009",
    merapi: "unmatched quote in environment variable `{0}`",
    javac: "unmatched quote in environment variable {0}",
    ecj: "unmatched quote in environment variable {0}",
};

pub const CLASS_NAMES_WITHOUT_PROCESSING: MessageKey = MessageKey {
    code: "M0010",
    merapi: "class names ({0}) are only accepted with annotation processing; source files must end in `.java`",
    javac: "Class names, '{0}', are only accepted if annotation processing is explicitly requested",
    ecj: "Class names, '{0}', are only accepted if annotation processing is explicitly requested",
};

pub const INVALID_MODE: MessageKey = MessageKey {
    code: "M0004",
    merapi: "unknown mode `{0}`, expected `merapi`, `javac` or `ecj`",
    javac: "invalid flag: --mode={0}",
    ecj: "Unrecognized option : --mode={0}",
};

pub const NOT_IMPLEMENTED: MessageKey = MessageKey {
    code: "M9999",
    merapi: "{0} is not implemented yet",
    javac: "{0} is not implemented yet",
    ecj: "{0} is not implemented yet",
};

pub const NO_JDK: MessageKey = MessageKey {
    code: "M0011",
    merapi: "cannot find a JDK: set JAVA_HOME or put `java` on the PATH",
    javac: "cannot find a JDK: set JAVA_HOME or put java on the PATH",
    ecj: "cannot find a JDK: set JAVA_HOME or put java on the PATH",
};

pub const RELEASE_NOT_SUPPORTED: MessageKey = MessageKey {
    code: "M0012",
    merapi: "release `{0}` is not supported by the JDK at `{1}`",
    javac: "release version {0} not supported",
    ecj: "Invalid value for --release argument:{0}",
};

pub const CANT_WRITE: MessageKey = MessageKey {
    code: "M0013",
    merapi: "cannot write `{0}`: {1}",
    javac: "error while writing {0}: {1}",
    ecj: "Problem writing {0}: {1}",
};

pub const BAD_VALUE_FOR_OPTION: MessageKey = MessageKey {
    code: "M0015",
    merapi: "bad value `{1}` for option `{0}`",
    javac: "bad value for {0} option: '{1}'",
    ecj: "Invalid value for {0} argument: {1}",
};

pub const NO_VALUE_FOR_OPTION: MessageKey = MessageKey {
    code: "M0016",
    merapi: "option `{0}` requires a value",
    javac: "no value for {0} option",
    ecj: "Missing argument to {0}",
};

pub const BAD_SOURCE_FILE: MessageKey = MessageKey {
    code: "M0017",
    merapi: "cannot access `{0}`: bad source file `{1}` does not contain class `{2}`",
    javac: "cannot access {0}\n  bad source file: {1}\n    file does not contain class {2}\n    Please remove or make sure it appears in the correct subdirectory of the sourcepath.",
    ecj: "The type {2} cannot be resolved: {1} does not contain it",
};

pub const CODEGEN_FAILED: MessageKey = MessageKey {
    code: "M0014",
    merapi: "cannot generate `{0}`: {1}",
    javac: "error while generating class {0}: {1}",
    ecj: "Problem generating {0}: {1}",
};
