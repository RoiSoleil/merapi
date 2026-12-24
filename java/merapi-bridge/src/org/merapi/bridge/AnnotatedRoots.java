package org.merapi.bridge;

import com.sun.tools.javac.api.JavacTaskImpl;
import com.sun.tools.javac.code.ClassFinder;
import com.sun.tools.javac.code.Flags;
import com.sun.tools.javac.code.Kinds;
import com.sun.tools.javac.code.Symbol;
import com.sun.tools.javac.code.Symtab;
import com.sun.tools.javac.processing.JavacFiler;
import com.sun.tools.javac.processing.JavacProcessingEnvironment;
import com.sun.tools.javac.util.Context;
import com.sun.tools.javac.util.MatchingUtils;
import com.sun.tools.javac.util.Names;
import java.lang.annotation.Annotation;
import java.lang.annotation.Inherited;
import java.lang.reflect.Field;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.HashSet;
import java.util.Iterator;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.function.Predicate;
import java.util.regex.Pattern;
import javax.annotation.processing.Completion;
import javax.annotation.processing.ProcessingEnvironment;
import javax.annotation.processing.Processor;
import javax.annotation.processing.RoundEnvironment;
import javax.lang.model.SourceVersion;
import javax.lang.model.element.AnnotationMirror;
import javax.lang.model.element.Element;
import javax.lang.model.element.ExecutableElement;
import javax.lang.model.element.TypeElement;
import javax.tools.JavaFileObject;

final class AnnotatedRoots {
    static final String MARK = "\u0001annotated";

    private record Unit(boolean kept, String pkg, String[] types, String[] declared, String[] supers, int[] mentions) {}

    private final String[] table;
    private final List<Unit> units = new ArrayList<>();
    private List<String> supported = List.of();
    private List<Pattern> patterns = List.of();
    private boolean[] roots;
    private String doubt;

    AnnotatedRoots(String[] answer) {
        table = answer[1].split("\n", -1);
        for (int i = 2; i < answer.length; i++) {
            String[] fields = answer[i].split("\n", -1);
            String[] numbers = words(fields[5]);
            int[] mentions = new int[numbers.length];
            for (int j = 0; j < numbers.length; j++) {
                mentions[j] = Integer.parseInt(numbers[j]);
            }
            units.add(new Unit(fields[0].equals("1"), fields[1], words(fields[2]), words(fields[3]), words(fields[4]),
                    mentions));
        }
    }

    private static String[] words(String text) {
        return text.isEmpty() ? new String[0] : text.split(" ");
    }

    String[] mentions() {
        return table.length == 1 && table[0].isEmpty() ? new String[0] : table;
    }

    private boolean supports(String name) {
        for (Pattern pattern : patterns) {
            if (pattern.matcher(name).matches()) {
                return true;
            }
        }
        return false;
    }

    int select(List<String> types, ClassLoader loader) {
        supported = types;
        patterns = new ArrayList<>();
        for (String type : types) {
            String name = type.substring(type.indexOf('/') + 1);
            if (MatchingUtils.isValidImportString(name)) {
                patterns.add(MatchingUtils.validImportStringToPattern(name));
            }
        }
        boolean[] matched = new boolean[table.length];
        boolean[] inherited = new boolean[table.length];
        for (int i = 0; i < table.length; i++) {
            String name = table[i].startsWith("+") ? table[i].substring(1) : table[i];
            matched[i] = supports(name);
            inherited[i] = matched[i] && inherited(loader, name);
        }
        roots = new boolean[units.size()];
        Map<String, List<Integer>> subclasses = new HashMap<>();
        List<String> pending = new ArrayList<>();
        for (int i = 0; i < roots.length; i++) {
            Unit unit = units.get(i);
            roots[i] = unit.kept();
            boolean spreads = false;
            for (int mention : unit.mentions()) {
                roots[i] |= matched[mention];
                spreads |= inherited[mention];
            }
            for (String name : unit.supers()) {
                subclasses.computeIfAbsent(name, key -> new ArrayList<>()).add(i);
            }
            if (spreads) {
                pending.addAll(List.of(unit.declared()));
            }
        }
        Set<String> seen = new HashSet<>(pending);
        for (int next = 0; next < pending.size(); next++) {
            for (int i : subclasses.getOrDefault(pending.get(next), List.of())) {
                roots[i] = true;
                for (String name : units.get(i).declared()) {
                    if (seen.add(name)) {
                        pending.add(name);
                    }
                }
            }
        }
        int count = 0;
        for (boolean root : roots) {
            count += root ? 1 : 0;
        }
        return count;
    }

    private static boolean inherited(ClassLoader loader, String name) {
        try {
            return loader == null || Class.forName(name, false, loader).isAnnotationPresent(Inherited.class);
        } catch (Throwable e) {
            return true;
        }
    }

    String[] description() {
        List<String> out = new ArrayList<>(supported);
        out.add("");
        for (int i = 0; i < roots.length; i++) {
            if (roots[i]) {
                out.add(Integer.toString(i));
            }
        }
        return out.toArray(new String[0]);
    }

    int supported() {
        return supported.size();
    }

    int size() {
        return units.size();
    }

    synchronized void doubt(String reason) {
        if (doubt == null) {
            doubt = reason;
        }
    }

    synchronized String doubt() {
        return doubt;
    }

    private List<JavaFileObject> files;

    void restrict(JavacTaskImpl task) throws ReflectiveOperationException {
        Field arguments = JavacTaskImpl.class.getDeclaredField("args");
        arguments.setAccessible(true);
        Object args = arguments.get(task);
        Field field = args.getClass().getDeclaredField("fileObjects");
        field.setAccessible(true);
        files = new ArrayList<>();
        for (Object file : (Set<?>) field.get(args)) {
            files.add((JavaFileObject) file);
        }
        if (files.size() != roots.length) {
            throw new IllegalStateException("files");
        }
        Set<JavaFileObject> kept = new LinkedHashSet<>();
        for (int i = 0; i < roots.length; i++) {
            if (roots[i]) {
                kept.add(files.get(i));
            }
        }
        field.set(args, kept);
    }

    void enter(Context context, Symbol.ModuleSymbol module) {
        try {
            register(context, module);
            JavacProcessingEnvironment env = JavacProcessingEnvironment.instance(context);
            List<JavaFileObject> others = new ArrayList<>();
            for (int i = 0; i < roots.length; i++) {
                if (!roots[i]) {
                    others.add(files.get(i));
                }
            }
            ((JavacFiler) env.getFiler()).setInitialState(others, List.of());
            Field discovered = JavacProcessingEnvironment.class.getDeclaredField("discoveredProcs");
            discovered.setAccessible(true);
            Object processors = discovered.get(env);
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
                    return new Watched(iterator.next());
                }
            });
        } catch (ReflectiveOperationException | RuntimeException e) {
            doubt("setup." + e.getClass().getSimpleName());
        }
    }

    private void register(Context context, Symbol.ModuleSymbol module) {
        Symtab syms = Symtab.instance(context);
        Names names = Names.instance(context);
        Symbol.Completer completer = ClassFinder.instance(context).getCompleter();
        for (int i = 0; i < roots.length; i++) {
            Unit unit = units.get(i);
            Symbol.PackageSymbol owner = unit.pkg().isEmpty() ? module.unnamedPackage
                    : syms.enterPackage(module, names.fromString(unit.pkg()));
            owner.complete();
            for (String type : unit.types()) {
                for (Symbol q = owner; q != null && q.kind == Kinds.Kind.PCK; q = q.owner) {
                    q.flags_field |= Flags.EXISTS;
                }
                Symbol.ClassSymbol symbol = syms.enterClass(module, names.fromString(type), owner);
                owner.members().enterIfAbsent(symbol);
                if (!roots[i]) {
                    if (symbol.isCompleted()) {
                        doubt("completed");
                        return;
                    }
                    symbol.classfile = files.get(i);
                    symbol.sourcefile = files.get(i);
                    symbol.flags_field |= Flags.SOURCE_SEEN;
                    symbol.completer = completer;
                }
            }
        }
    }

    static final class Unsupported extends Error {
        Unsupported(String message) {
            super(message, null, false, false);
        }
    }

    Unsupported refuse(String reason) {
        doubt(reason);
        return new Unsupported(reason);
    }

    private final class Watched implements Processor {
        private final Processor processor;

        Watched(Processor processor) {
            this.processor = processor;
        }

        @Override
        public Set<String> getSupportedOptions() {
            return processor.getSupportedOptions();
        }

        @Override
        public Set<String> getSupportedAnnotationTypes() {
            return processor.getSupportedAnnotationTypes();
        }

        @Override
        public SourceVersion getSupportedSourceVersion() {
            return processor.getSupportedSourceVersion();
        }

        @Override
        public void init(ProcessingEnvironment env) {
            processor.init(env);
        }

        @Override
        public boolean process(Set<? extends TypeElement> annotations, RoundEnvironment round) {
            return processor.process(annotations, new WatchedRound(round));
        }

        @Override
        public Iterable<? extends Completion> getCompletions(Element element, AnnotationMirror annotation,
                ExecutableElement member, String text) {
            return processor.getCompletions(element, annotation, member, text);
        }
    }

    private final class WatchedRound implements RoundEnvironment {
        private final RoundEnvironment round;

        WatchedRound(RoundEnvironment round) {
            this.round = round;
        }

        @Override
        public boolean processingOver() {
            return round.processingOver();
        }

        @Override
        public boolean errorRaised() {
            return round.errorRaised();
        }

        @Override
        public Set<? extends Element> getRootElements() {
            throw refuse("root-elements");
        }

        private <T> void check(Iterable<T> annotations, Predicate<T> known) {
            for (T annotation : annotations) {
                if (!known.test(annotation)) {
                    throw refuse("other-annotation");
                }
            }
        }

        private boolean known(TypeElement annotation) {
            return annotation == null || supports(annotation.getQualifiedName().toString());
        }

        private boolean known(Class<? extends Annotation> annotation) {
            return annotation == null || annotation.getCanonicalName() == null
                    || supports(annotation.getCanonicalName());
        }

        @Override
        public Set<? extends Element> getElementsAnnotatedWith(TypeElement annotation) {
            check(java.util.Collections.singleton(annotation), this::known);
            return round.getElementsAnnotatedWith(annotation);
        }

        @Override
        public Set<? extends Element> getElementsAnnotatedWithAny(TypeElement... annotations) {
            check(java.util.Arrays.asList(annotations), this::known);
            return round.getElementsAnnotatedWithAny(annotations);
        }

        @Override
        public Set<? extends Element> getElementsAnnotatedWith(Class<? extends Annotation> annotation) {
            check(java.util.Collections.singleton(annotation), this::known);
            return round.getElementsAnnotatedWith(annotation);
        }

        @Override
        public Set<? extends Element> getElementsAnnotatedWithAny(Set<Class<? extends Annotation>> annotations) {
            check(annotations, this::known);
            return round.getElementsAnnotatedWithAny(annotations);
        }

        @Override
        public String toString() {
            throw refuse("root-elements");
        }
    }
}
