package org.merapi.testproc;

import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.StandardCopyOption;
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
@SupportedOptions({"tag.init", "tag.old", "tag.banner", "tag.lookup", "tag.inspect", "tag.package", "tag.write", "tag.log", "tag.tee", "tag.read", "tag.reopen", "tag.elements", "tag.copyFrom", "tag.copyTo", "tag.linkPath", "tag.linkTarget", "tag.lookupAfter"})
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
        if (env.getOptions().containsKey("tag.elements")) {
            Object elements = env.getElementUtils();
            boolean fast = false;
            try {
                java.lang.reflect.Field field = elements.getClass().getDeclaredField("fast");
                field.setAccessible(true);
                fast = field.getBoolean(elements);
            } catch (Throwable e) {
            }
            env.getMessager().printMessage(Diagnostic.Kind.NOTE,
                    "tag elements " + elements.getClass().getName() + " " + fast);
        }
        String copyFrom = env.getOptions().get("tag.copyFrom");
        String copyTo = env.getOptions().get("tag.copyTo");
        if (copyFrom != null && copyTo != null) {
            try {
                Path target = Path.of(copyTo);
                Path parent = target.getParent();
                if (parent != null) {
                    Files.createDirectories(parent);
                }
                Files.copy(Path.of(copyFrom), target, StandardCopyOption.REPLACE_EXISTING);
            } catch (java.io.IOException e) {
                throw new java.io.UncheckedIOException(e);
            }
        }
        String linkPath = env.getOptions().get("tag.linkPath");
        String linkTarget = env.getOptions().get("tag.linkTarget");
        if (linkPath != null && linkTarget != null) {
            try {
                Path link = Path.of(linkPath);
                Files.deleteIfExists(link);
                Files.createSymbolicLink(link, Path.of(linkTarget));
            } catch (java.io.IOException e) {
                throw new java.io.UncheckedIOException(e);
            }
        }
        String lookupAfter = env.getOptions().get("tag.lookupAfter");
        if (lookupAfter != null) {
            env.getMessager().printMessage(Diagnostic.Kind.NOTE,
                    "tag lookup " + lookupAfter + " " + (env.getElementUtils().getTypeElement(lookupAfter) != null));
        }
        String inspect = env.getOptions().get("tag.inspect");
        if (inspect != null) {
            TypeElement type = env.getElementUtils().getTypeElement(inspect);
            if (type == null) {
                env.getMessager().printMessage(Diagnostic.Kind.NOTE, "tag inspect " + inspect + " null");
            } else {
                StringBuilder members = new StringBuilder();
                for (Element member : type.getEnclosedElements()) {
                    if (members.length() > 0) {
                        members.append(',');
                    }
                    members.append(member.getSimpleName());
                }
                env.getMessager().printMessage(Diagnostic.Kind.NOTE,
                        "tag inspect " + inspect + " " + type.getQualifiedName() + " [" + members + "]");
            }
        }
        String pkg = env.getOptions().get("tag.package");
        if (pkg != null) {
            javax.lang.model.element.PackageElement element = env.getElementUtils().getPackageElement(pkg);
            if (element == null) {
                env.getMessager().printMessage(Diagnostic.Kind.NOTE, "tag package " + pkg + " null");
            } else {
                StringBuilder members = new StringBuilder();
                for (Element member : element.getEnclosedElements()) {
                    if (members.length() > 0) {
                        members.append(',');
                    }
                    members.append(member.getSimpleName());
                }
                env.getMessager().printMessage(Diagnostic.Kind.NOTE,
                        "tag package " + pkg + " " + element.getQualifiedName() + " [" + members + "]");
            }
        }
        if (env.getOptions().containsKey("tag.read")) {
            boolean found;
            try (java.io.InputStream in = env.getFiler()
                    .getResource(javax.tools.StandardLocation.CLASS_OUTPUT, "", "tag.txt").openInputStream()) {
                found = true;
            } catch (java.io.IOException e) {
                found = false;
            }
            env.getMessager().printMessage(Diagnostic.Kind.NOTE, "tag read " + found);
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
        if (env.getOptions().containsKey("tag.reopen")) {
            String outcome;
            try {
                env.getFiler().createResource(javax.tools.StandardLocation.CLASS_OUTPUT, "", "tag-reopen.txt");
                env.getFiler().getResource(javax.tools.StandardLocation.CLASS_OUTPUT, "", "tag-reopen.txt");
                outcome = "allowed";
            } catch (javax.annotation.processing.FilerException e) {
                outcome = "refused";
            } catch (java.io.IOException e) {
                outcome = "failed";
            }
            env.getMessager().printMessage(Diagnostic.Kind.NOTE, "tag reopen " + outcome);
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
