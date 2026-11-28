package org.merapi.bridge;

import java.io.PrintWriter;
import java.io.StringWriter;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;
import javax.tools.Diagnostic;
import javax.tools.DiagnosticListener;
import javax.tools.JavaCompiler;
import javax.tools.JavaFileObject;
import javax.tools.StandardJavaFileManager;
import javax.tools.ToolProvider;

public final class Host {
    private Host() {
    }

    static final class Collector implements DiagnosticListener<JavaFileObject> {
        final List<String> fields = new ArrayList<>();

        @Override
        public void report(Diagnostic<? extends JavaFileObject> d) {
            JavaFileObject source = d.getSource();
            String path = "";
            if (source != null) {
                java.net.URI uri = source.toUri();
                path = "file".equals(uri.getScheme()) ? java.nio.file.Path.of(uri).toString() : source.getName();
            }
            fields.add(d.getKind().name());
            fields.add(d.getCode() == null ? "" : d.getCode());
            fields.add(path);
            fields.add(Long.toString(d.getPosition()));
            fields.add(Long.toString(d.getLineNumber()));
            fields.add(Long.toString(d.getColumnNumber()));
            fields.add(d.getMessage(null));
        }
    }

    public static Object[] process(String[] options, String[] files, String[] classNames) {
        JavaCompiler compiler = ToolProvider.getSystemJavaCompiler();
        Collector collector = new Collector();
        StringWriter out = new StringWriter();
        if (compiler == null) {
            return new Object[] {"unavailable", new String[0], new String[0], new String[0], new String[0], ""};
        }
        String status;
        RecordingFileManager fileManager = null;
        try {
            StandardJavaFileManager standard = compiler.getStandardFileManager(collector, null, null);
            fileManager = new RecordingFileManager(standard);
            Iterable<? extends JavaFileObject> units = standard.getJavaFileObjects(files);
            JavaCompiler.CompilationTask task = compiler.getTask(out, fileManager, collector,
                    Arrays.asList(options), classNames.length == 0 ? null : Arrays.asList(classNames), units);
            status = task.call() ? "ok" : "error";
        } catch (IllegalArgumentException e) {
            out.write(e.getMessage() == null ? e.toString() : e.getMessage());
            out.write(System.lineSeparator());
            status = "usage";
        } catch (RuntimeException e) {
            Throwable cause = e.getCause() == null ? e : e.getCause();
            PrintWriter writer = new PrintWriter(out);
            writer.print(System.lineSeparator() + System.lineSeparator()
                    + "An annotation processor threw an uncaught exception." + System.lineSeparator()
                    + "Consult the following stack trace for details." + System.lineSeparator());
            cause.printStackTrace(writer);
            writer.flush();
            status = "abnormal";
        } finally {
            if (fileManager != null) {
                try {
                    fileManager.close();
                } catch (java.io.IOException e) {
                    out.write(e.toString());
                }
            }
        }
        List<String> sources = fileManager == null ? List.of() : fileManager.sources;
        List<String> classes = fileManager == null ? List.of() : fileManager.classes;
        List<String> resources = fileManager == null ? List.of() : fileManager.resources;
        return new Object[] {
            status,
            collector.fields.toArray(new String[0]),
            sources.toArray(new String[0]),
            classes.toArray(new String[0]),
            resources.toArray(new String[0]),
            out.toString()
        };
    }
}
