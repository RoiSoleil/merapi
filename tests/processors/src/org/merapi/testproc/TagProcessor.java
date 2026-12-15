package org.merapi.testproc;

import java.util.Set;
import javax.annotation.processing.AbstractProcessor;
import javax.annotation.processing.ProcessingEnvironment;
import javax.annotation.processing.RoundEnvironment;
import javax.annotation.processing.SupportedAnnotationTypes;
import javax.annotation.processing.SupportedOptions;
import javax.lang.model.SourceVersion;
import javax.lang.model.element.Element;
import javax.lang.model.element.TypeElement;
import javax.tools.Diagnostic;

@SupportedAnnotationTypes({"org.merapi.testproc.Tag", "org.merapi.testproc.TypeTag"})
@SupportedOptions({"tag.init", "tag.old", "tag.banner", "tag.lookup", "tag.write", "tag.log", "tag.tee"})
public final class TagProcessor extends AbstractProcessor {
    @Override
    public synchronized void init(ProcessingEnvironment env) {
        super.init(env);
        if (env.getOptions().containsKey("tag.init")) {
            env.getMessager().printMessage(Diagnostic.Kind.NOTE, "tag init");
        }
        if (env.getOptions().containsKey("tag.banner")) {
            System.err.println("tag banner");
        }
        if (env.getOptions().containsKey("tag.log")) {
            Object shared = System.getProperties().get("tag.log.handler");
            if (!(shared instanceof java.util.logging.Handler)) {
                shared = new java.util.logging.StreamHandler(System.err, new java.util.logging.Formatter() {
                    @Override
                    public String format(java.util.logging.LogRecord record) {
                        return record.getMessage() + System.lineSeparator();
                    }
                });
                System.getProperties().put("tag.log.handler", shared);
            }
            java.util.logging.Handler handler = (java.util.logging.Handler) shared;
            handler.publish(new java.util.logging.LogRecord(java.util.logging.Level.INFO, "tag log"));
            handler.flush();
        }
        String lookup = env.getOptions().get("tag.lookup");
        if (lookup != null) {
            env.getMessager().printMessage(Diagnostic.Kind.NOTE,
                    "tag lookup " + lookup + " " + (env.getElementUtils().getTypeElement(lookup) != null));
        }
        boolean tee = env.getOptions().containsKey("tag.tee");
        int[] lines = {0};
        if (tee) {
            java.io.PrintStream previous = System.err;
            System.setErr(new java.io.PrintStream(new java.io.OutputStream() {
                @Override
                public void write(int b) {
                    if (b == '\n') {
                        lines[0]++;
                    }
                    previous.write(b);
                }

                @Override
                public void write(byte[] b, int off, int len) {
                    for (int i = off; i < off + len; i++) {
                        if (b[i] == '\n') {
                            lines[0]++;
                        }
                    }
                    previous.write(b, off, len);
                }

                @Override
                public void flush() {
                    previous.flush();
                }
            }, true));
        }
        if (env.getOptions().containsKey("tag.write")) {
            try (java.io.Writer writer = env.getFiler()
                    .createResource(javax.tools.StandardLocation.CLASS_OUTPUT, "", "tag.txt").openWriter()) {
                writer.write("tag\n");
            } catch (java.io.IOException e) {
                throw new java.io.UncheckedIOException(e);
            }
        }
        if (tee) {
            Thread worker = new Thread(() -> System.err.println("tag worker"));
            worker.start();
            try {
                worker.join();
            } catch (InterruptedException e) {
                Thread.currentThread().interrupt();
            }
            System.err.println("tag main");
            int seen = lines[0];
            System.err.println("tag tee " + seen);
        }
    }

    @Override
    public SourceVersion getSupportedSourceVersion() {
        return processingEnv.getOptions().containsKey("tag.old")
                ? SourceVersion.RELEASE_17
                : SourceVersion.latestSupported();
    }

    @Override
    public boolean process(Set<? extends TypeElement> annotations, RoundEnvironment env) {
        for (TypeElement annotation : annotations) {
            for (Element element : env.getElementsAnnotatedWith(annotation)) {
                processingEnv.getMessager().printMessage(Diagnostic.Kind.NOTE,
                        "tag " + element.getKind() + " " + element);
            }
        }
        return true;
    }
}
