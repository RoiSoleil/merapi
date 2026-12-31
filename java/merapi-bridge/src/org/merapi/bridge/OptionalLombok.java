package org.merapi.bridge;

import java.lang.reflect.Field;
import java.util.Iterator;
import java.util.List;
import java.util.Set;

import javax.annotation.processing.Completion;
import javax.annotation.processing.ProcessingEnvironment;
import javax.annotation.processing.Processor;
import javax.annotation.processing.RoundEnvironment;
import javax.lang.model.SourceVersion;
import javax.lang.model.element.AnnotationMirror;
import javax.lang.model.element.Element;
import javax.lang.model.element.ExecutableElement;
import javax.lang.model.element.TypeElement;

import com.sun.tools.javac.processing.JavacProcessingEnvironment;
import com.sun.tools.javac.util.Context;

final class OptionalLombok implements Processor {
    static final String OPTION = "-XDmerapi.processors=discovered";
    static final String SKIPPED = "merapi.lombok.skipped";

    private final Processor processor;
    private final List<String> messages;
    private boolean failed;

    private OptionalLombok(Processor processor, List<String> messages) {
        this.processor = processor;
        this.messages = messages;
    }

    static void install(Context context, List<String> messages) {
        try {
            Field discovered = JavacProcessingEnvironment.class.getDeclaredField("discoveredProcs");
            discovered.setAccessible(true);
            Object processors = discovered.get(JavacProcessingEnvironment.instance(context));
            if (processors == null) {
                return;
            }
            Field field = processors.getClass().getDeclaredField("processorIterator");
            field.setAccessible(true);
            @SuppressWarnings("unchecked")
            Iterator<? extends Processor> iterator = (Iterator<? extends Processor>) field.get(processors);
            field.set(processors, new Iterator<Processor>() {
                @Override
                public boolean hasNext() {
                    return iterator.hasNext();
                }

                @Override
                public Processor next() {
                    Processor next = iterator.next();
                    return next.getClass().getName().startsWith("lombok.") ? new OptionalLombok(next, messages) : next;
                }
            });
        } catch (ReflectiveOperationException | RuntimeException e) {
            return;
        }
    }

    @Override
    public void init(ProcessingEnvironment env) {
        try {
            processor.init(env);
        } catch (RuntimeException | LinkageError e) {
            failed = true;
            java.security.CodeSource source = processor.getClass().getProtectionDomain().getCodeSource();
            String origin = source == null ? "" : source.getLocation().getPath();
            messages.addAll(List.of("WARNING", SKIPPED, origin, "-1", "-1", "-1", e.toString(), "front", "other", "0"));
        }
    }

    @Override
    public Set<String> getSupportedOptions() {
        return failed ? Set.of() : processor.getSupportedOptions();
    }

    @Override
    public Set<String> getSupportedAnnotationTypes() {
        return failed ? Set.of() : processor.getSupportedAnnotationTypes();
    }

    @Override
    public SourceVersion getSupportedSourceVersion() {
        return failed ? SourceVersion.latest() : processor.getSupportedSourceVersion();
    }

    @Override
    public boolean process(Set<? extends TypeElement> annotations, RoundEnvironment round) {
        return !failed && processor.process(annotations, round);
    }

    @Override
    public Iterable<? extends Completion> getCompletions(Element element, AnnotationMirror annotation,
            ExecutableElement member, String userText) {
        return failed ? List.of() : processor.getCompletions(element, annotation, member, userText);
    }
}
