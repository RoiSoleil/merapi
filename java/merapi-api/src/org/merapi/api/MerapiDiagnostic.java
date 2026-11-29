package org.merapi.api;

import java.util.Locale;
import javax.tools.Diagnostic;
import javax.tools.JavaFileObject;

final class MerapiDiagnostic implements Diagnostic<JavaFileObject> {
    private final Kind kind;
    private final String code;
    private final String message;
    private final JavaFileObject source;
    private final long start;
    private final long end;
    private final long line;
    private final long column;

    MerapiDiagnostic(Kind kind, String code, String message, JavaFileObject source, long start, long end,
            long line, long column) {
        this.kind = kind;
        this.code = code;
        this.message = message;
        this.source = source;
        this.start = start;
        this.end = end;
        this.line = line;
        this.column = column;
    }

    @Override
    public Kind getKind() {
        return kind;
    }

    @Override
    public JavaFileObject getSource() {
        return source;
    }

    @Override
    public long getPosition() {
        return start;
    }

    @Override
    public long getStartPosition() {
        return start;
    }

    @Override
    public long getEndPosition() {
        return end;
    }

    @Override
    public long getLineNumber() {
        return line;
    }

    @Override
    public long getColumnNumber() {
        return column;
    }

    @Override
    public String getCode() {
        return code;
    }

    @Override
    public String getMessage(Locale locale) {
        return message;
    }

    @Override
    public String toString() {
        String prefix = switch (kind) {
            case ERROR -> "error: ";
            case WARNING, MANDATORY_WARNING -> "warning: ";
            default -> "Note: ";
        };
        return source == null ? prefix + message : source.getName() + ":" + line + ": " + prefix + message;
    }
}
