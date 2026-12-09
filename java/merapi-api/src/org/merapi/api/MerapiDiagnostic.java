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
        String text = source == null ? prefix + message : source.getName() + ":" + line + ": " + prefix + message;
        String shown = sourceLine();
        if (shown == null) {
            return text;
        }
        int nl = text.indexOf('\n');
        return nl < 0 ? text + shown : text.substring(0, nl) + shown + text.substring(nl);
    }

    private String sourceLine() {
        if (source == null || start < 0) {
            return null;
        }
        CharSequence content;
        try {
            content = source.getCharContent(true);
        } catch (java.io.IOException | RuntimeException e) {
            return null;
        }
        if (content == null || start > content.length()) {
            return null;
        }
        int pos = (int) start;
        int begin = pos;
        while (begin > 0 && content.charAt(begin - 1) != '\n' && content.charAt(begin - 1) != '\r') {
            begin--;
        }
        int stop = pos;
        while (stop < content.length() && content.charAt(stop) != '\n' && content.charAt(stop) != '\r') {
            stop++;
        }
        StringBuilder out = new StringBuilder("\n").append(content, begin, stop).append('\n');
        for (int i = begin; i < pos; i++) {
            out.append(content.charAt(i) == '\t' ? '\t' : ' ');
        }
        return out.append('^').toString();
    }
}
