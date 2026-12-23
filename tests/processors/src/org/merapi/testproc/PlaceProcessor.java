package org.merapi.testproc;

import com.sun.source.util.Trees;
import com.sun.tools.javac.code.Flags;
import com.sun.tools.javac.code.TypeTag;
import com.sun.tools.javac.processing.JavacProcessingEnvironment;
import com.sun.tools.javac.tree.JCTree;
import com.sun.tools.javac.tree.TreeMaker;
import com.sun.tools.javac.util.Context;
import com.sun.tools.javac.util.List;
import com.sun.tools.javac.util.Name;
import com.sun.tools.javac.util.Names;
import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.io.OutputStream;
import java.lang.reflect.Field;
import java.nio.charset.StandardCharsets;
import java.util.Map;
import java.util.Set;
import javax.annotation.processing.AbstractProcessor;
import javax.annotation.processing.Messager;
import javax.annotation.processing.ProcessingEnvironment;
import javax.annotation.processing.RoundEnvironment;
import javax.annotation.processing.SupportedAnnotationTypes;
import javax.lang.model.SourceVersion;
import javax.lang.model.element.Element;
import javax.lang.model.element.ElementKind;
import javax.lang.model.element.TypeElement;
import javax.tools.Diagnostic;
import javax.tools.FileObject;
import javax.tools.ForwardingJavaFileManager;
import javax.tools.ForwardingJavaFileObject;
import javax.tools.JavaFileManager;
import javax.tools.JavaFileObject;

@SupportedAnnotationTypes("org.merapi.testproc.Place")
public final class PlaceProcessor extends AbstractProcessor {
    private static final long COMPACT_RECORD = 1L << 51;
    private TreeMaker make;
    private Names names;

    @Override
    public SourceVersion getSupportedSourceVersion() {
        return SourceVersion.latestSupported();
    }

    @Override
    public synchronized void init(ProcessingEnvironment env) {
        super.init(env);
        Context context = ((JavacProcessingEnvironment) env).getContext();
        make = TreeMaker.instance(context);
        names = Names.instance(context);
        try {
            Field table = Context.class.getDeclaredField("ht");
            table.setAccessible(true);
            @SuppressWarnings("unchecked")
            Map<Object, Object> values = (Map<Object, Object>) table.get(context);
            JavaFileManager files = context.get(JavaFileManager.class);
            JavaFileManager outputs = new Outputs(files, env.getMessager());
            values.replaceAll((key, value) -> value == files ? outputs : value);
            Class<?> writer = Class.forName("com.sun.tools.javac.jvm.ClassWriter");
            Field manager = writer.getDeclaredField("fileManager");
            manager.setAccessible(true);
            manager.set(writer.getMethod("instance", Context.class).invoke(null, context), outputs);
        } catch (ReflectiveOperationException e) {
            throw new IllegalStateException(e);
        }
    }

    private static final class Outputs extends ForwardingJavaFileManager<JavaFileManager> {
        private final Messager messager;

        Outputs(JavaFileManager files, Messager messager) {
            super(files);
            this.messager = messager;
        }

        @Override
        public JavaFileObject getJavaFileForOutput(Location location, String name, JavaFileObject.Kind kind,
                FileObject sibling) throws IOException {
            JavaFileObject file = super.getJavaFileForOutput(location, name, kind, sibling);
            return kind == JavaFileObject.Kind.CLASS ? new Replaced(file, name, messager) : file;
        }
    }

    private static final class Replaced extends ForwardingJavaFileObject<JavaFileObject> {
        private final String name;
        private final Messager messager;

        Replaced(JavaFileObject file, String name, Messager messager) {
            super(file);
            this.name = name;
            this.messager = messager;
        }

        @Override
        public OutputStream openOutputStream() throws IOException {
            OutputStream out = super.openOutputStream();
            return new ByteArrayOutputStream() {
                @Override
                public void close() throws IOException {
                    String text = new String(toByteArray(), StandardCharsets.ISO_8859_1);
                    out.write(text.replace("INTERCEPTED?", "INTERCEPTED!").getBytes(StandardCharsets.ISO_8859_1));
                    out.close();
                    if (text.contains("INTERCEPTED?")) {
                        messager.printMessage(Diagnostic.Kind.WARNING, "intercepted " + name);
                    }
                }
            };
        }
    }

    @Override
    public boolean process(Set<? extends TypeElement> annotations, RoundEnvironment env) {
        Trees trees = Trees.instance(processingEnv);
        for (Element element : env.getElementsAnnotatedWith(Place.class)) {
            if (element.getKind() == ElementKind.METHOD) {
                JCTree.JCMethodDecl method = (JCTree.JCMethodDecl) trees.getTree(element);
                method.body.stats = method.body.stats.prepend(print(method.mods.annotations.head.pos, "enter"));
                continue;
            }
            JCTree.JCClassDecl type = (JCTree.JCClassDecl) trees.getTree(element);
            if (element.getKind() == ElementKind.RECORD) {
                record(type);
            } else {
                type(type);
            }
        }
        return true;
    }

    private Name name(String text) {
        return names.fromString(text);
    }

    private JCTree.JCStatement print(int position, String text) {
        make.at(position);
        return make.Exec(make.Apply(List.nil(), make.Select(make.Select(make.Ident(name("System")), name("out")),
                name("println")), List.of(make.Literal(text))));
    }

    private void record(JCTree.JCClassDecl type) {
        int position = type.mods.annotations.head.pos;
        for (JCTree member : type.defs) {
            if (member instanceof JCTree.JCMethodDecl method && (method.mods.flags & Flags.GENERATEDCONSTR) != 0) {
                make.at(position);
                method.mods = make.Modifiers(Flags.PUBLIC | COMPACT_RECORD);
                method.body = make.Block(0, List.of(print(position, "record")));
                method.pos = position;
                for (JCTree.JCVariableDecl parameter : method.params) {
                    for (JCTree field : type.defs) {
                        if (field instanceof JCTree.JCVariableDecl component && component.name == parameter.name) {
                            parameter.pos = component.pos;
                        }
                    }
                }
            }
        }
    }

    private void type(JCTree.JCClassDecl type) {
        int position = type.mods.annotations.head.pos;
        List<JCTree> added = List.nil();
        for (JCTree member : type.defs) {
            if (member instanceof JCTree.JCVariableDecl field && (field.mods.flags & Flags.STATIC) == 0) {
                make.at(field.pos);
                added = added.append(make.MethodDef(make.Modifiers(Flags.PUBLIC), name("get_" + field.name),
                        (JCTree.JCExpression) field.vartype.clone(), List.nil(), List.nil(), List.nil(),
                        make.Block(0, List.of(make.Return(make.Select(make.Ident(name("this")), field.name)))), null));
            }
        }
        if (type.name.contentEquals("Bad")) {
            make.at(position);
            added = added.append(make.MethodDef(make.Modifiers(0), name("bad"), make.TypeIdent(TypeTag.INT), List.nil(),
                    List.nil(), List.nil(), make.Block(0, List.of(make.Return(make.Binary(JCTree.Tag.PLUS,
                            make.Ident(name("missing")), make.Ident(name("absent")))))), null));
            for (String gone : new String[] {"gone", "other"}) {
                JCTree.JCModifiers modifiers = gone.equals("other") ? make.Modifiers(0) : make.Modifiers(0,
                        List.of(make.Annotation(make.Ident(name("Deprecated")), List.nil())));
                added = added.append(make.MethodDef(modifiers, name(gone), make.Ident(name("Object")), List.nil(),
                        List.nil(), List.nil(), make.Block(0, List.of(make.Return(make.TypeCast(
                                make.Ident(name("Gone")), make.Literal(TypeTag.BOT, null))))), null));
            }
        }
        type.defs = type.defs.appendList(added);
        make.at(position);
        JCTree.JCVariableDecl parameter = make.VarDef(make.Modifiers(Flags.PARAMETER), name("n"),
                make.TypeIdent(TypeTag.INT), null);
        type.defs = type.defs.appendList(List.of(
                make.MethodDef(make.Modifiers(Flags.PUBLIC), names.init, null, List.nil(), List.nil(), List.nil(),
                        make.Block(0, List.nil()), null),
                make.MethodDef(make.Modifiers(Flags.PUBLIC), names.init, null, List.nil(), List.of(parameter),
                        List.nil(), make.Block(0, List.of(make.Exec(make.Apply(List.nil(),
                                make.Ident(names._this), List.nil())), print(position, "INTERCEPTED?"))), null)));
        for (JCTree member : type.defs) {
            if (member instanceof JCTree.JCMethodDecl method && (method.mods.flags & Flags.GENERATEDCONSTR) != 0) {
                type.defs = List.filter(type.defs, method);
            }
        }
        make.at(position);
        JCTree.JCBlock two = make.Block(0, List.of(
                make.If(make.Binary(JCTree.Tag.GT, make.Ident(name("n")), make.Literal(1)),
                        make.Return(make.Ident(name("n"))), null),
                make.Return(make.Literal(0))));
        JCTree.JCMethodDecl nested = make.MethodDef(make.Modifiers(Flags.STATIC), name("pick"),
                make.TypeIdent(TypeTag.INT), List.nil(), List.of(make.VarDef(make.Modifiers(Flags.PARAMETER),
                        name("n"), make.TypeIdent(TypeTag.INT), null)), List.nil(), two, null);
        type.defs = type.defs.append(make.ClassDef(make.Modifiers(Flags.PUBLIC | Flags.STATIC), name("Placed"),
                List.nil(), null, List.nil(), List.of(nested)));
    }
}
