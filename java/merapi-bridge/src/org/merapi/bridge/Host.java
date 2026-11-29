package org.merapi.bridge;

import java.io.ByteArrayOutputStream;
import java.io.PrintStream;
import java.io.PrintWriter;
import java.io.StringWriter;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;
import java.util.Map;
import com.sun.source.util.JavacTask;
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

    private static final String NL = System.lineSeparator();

    private static void trace(StringWriter out, String header, Throwable t) {
        PrintWriter writer = new PrintWriter(out);
        writer.print(header);
        t.printStackTrace(writer);
        writer.flush();
    }

    public static Object[] process(String[] options, String[] files, String[] classNames) {
        JavaCompiler compiler = ToolProvider.getSystemJavaCompiler();
        Collector collector = new Collector();
        StringWriter out = new StringWriter();
        if (compiler == null) {
            return new Object[] {"unavailable", new String[0], new String[0], new String[0], new String[0], "", "",
                new String[0], new String[0]};
        }
        String status;
        List<String> rewritten = new ArrayList<>();
        List<String> failures = new ArrayList<>();
        RecordingFileManager fileManager = null;
        PrintStream savedOut = System.out;
        ByteArrayOutputStream stdout = new ByteArrayOutputStream();
        System.setOut(new PrintStream(stdout, true));
        try {
            StandardJavaFileManager standard = compiler.getStandardFileManager(collector, null, null);
            fileManager = new RecordingFileManager(standard);
            Iterable<? extends JavaFileObject> units = standard.getJavaFileObjects(files);
            JavaCompiler.CompilationTask task = compiler.getTask(out, fileManager, collector,
                    Arrays.asList(options), classNames.length == 0 ? null : Arrays.asList(classNames), units);
            Reemitter reemitter = null;
            if (task instanceof JavacTask javacTask) {
                reemitter = new Reemitter(javacTask);
                if (reemitter.available()) {
                    javacTask.addTaskListener(reemitter);
                } else {
                    reemitter = null;
                }
            }
            status = task.call() ? "ok" : "error";
            if (reemitter != null && status.equals("ok")) {
                for (Map.Entry<String, String> unit : reemitter.reemit().entrySet()) {
                    rewritten.add(unit.getKey());
                    rewritten.add(unit.getValue());
                }
                for (Map.Entry<String, String> failure : reemitter.failures.entrySet()) {
                    failures.add(failure.getKey());
                    failures.add(failure.getValue());
                }
            }
        } catch (IllegalArgumentException e) {
            out.write(e.getMessage() == null ? e.toString() : e.getMessage());
            out.write(NL);
            status = "usage";
        } catch (IllegalStateException e) {
            Throwable cause = e.getCause();
            boolean resource = cause instanceof OutOfMemoryError || cause instanceof StackOverflowError;
            boolean fatal = cause != null && cause.getClass().getName().equals("com.sun.tools.javac.util.FatalError");
            status = resource || fatal ? "syserr" : "abnormal";
            if (cause == null) {
                trace(out, "", e);
            }
        } catch (RuntimeException e) {
            if (e.getClass() == RuntimeException.class && e.getCause() != null) {
                trace(out, NL + NL + "An annotation processor threw an uncaught exception." + NL
                        + "Consult the following stack trace for details." + NL, e.getCause());
                status = "syserr";
            } else {
                trace(out, "", e);
                status = "abnormal";
            }
        } catch (OutOfMemoryError | StackOverflowError e) {
            trace(out, NL + NL + "The system is out of resources." + NL
                    + "Consult the following stack trace for details." + NL, e);
            status = "syserr";
        } catch (Throwable e) {
            trace(out, "", e);
            status = "abnormal";
        } finally {
            System.out.flush();
            System.setOut(savedOut);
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
            out.toString(),
            stdout.toString(),
            rewritten.toArray(new String[0]),
            failures.toArray(new String[0])
        };
    }
}
