package p;

import java.lang.annotation.Annotation;
import java.lang.reflect.*;
import java.util.*;
import p.Annos.*;

@Info(value = "main", number = Constants.ANSWER, color = Color.RED, tags = {"a", "b"},
    type = String[].class, num = Long.class, counts = 9, nested = @Nested(level = 5, name = "n"))
@Tag("one")
@Tag("two")
@Invisible("hidden")
@SourceOnly
@DefaultRetention(3)
@Deprecated(since = "1.0", forRemoval = false)
@SuppressWarnings("unused")
public class Main {
    @Info(letter = 'q', ratio = -0.5f, precise = 1e300, flag = false, big = Long.MIN_VALUE,
        small = Short.MAX_VALUE, tiny = Byte.MIN_VALUE)
    @Both
    public @NonNull String field = "f";

    @Info(type = int.class)
    public int[] numbers;

    @Info(type = void.class)
    public static final String CONST = "c";

    public @NonNull String @NonNull [] matrix;

    @Info("ctor")
    public Main() { }

    @Info("ctor2")
    public Main(@Info("p0") int a, @Invisible("p1") @Tag("x") @Tag("y") String b, long c) { }

    @Info(nesteds = {})
    @Both
    public @NonNull String method(@NonNull @Both String s, @Info @SourceOnly int i) {
        return s + i;
    }

    @Override
    @Tag("only")
    public String toString() {
        return "Main";
    }

    public void varargs(@Info String... rest) { }

    @Info(Annos.PREFIX + 1 + 'c' + 2L)
    public static void statics(@Info(number = -1) Map<String, List<Integer>> m) { }

    public enum Kind {
        @Info("first") FIRST,
        @Tag("s1") @Tag("s2") SECOND,
        THIRD;

        @Info("enum-ctor")
        Kind() { }
    }

    public record Point(@Info("x-comp") int x, @Both @Tag("y") int y, @NonNull String label) {
        @Info("compact")
        public Point { }
    }

    public record Pair(@Info("first") String first, String second) {
        public Pair(@Invisible("explicit") String first, @Info("second") String second) {
            this.first = first;
            this.second = second;
        }

        @Info("accessor")
        public String second() {
            return second;
        }
    }

    public class Inner {
        @Info("inner-ctor")
        public Inner(@Info("inner-p") int v) { }
    }

    public static class Child extends Main { }

    public interface Generic<T> {
        @Info("generic")
        T get();
    }

    public static class Impl implements Generic<String> {
        @Info("impl")
        public String get() {
            return "impl";
        }
    }

    static String show(Annotation[] annotations) {
        List<String> out = new ArrayList<>();
        for (Annotation a : annotations) {
            out.add(canon(a));
        }
        return out.toString();
    }

    static String canon(Object value) {
        if (value instanceof Annotation) {
            Annotation a = (Annotation) value;
            Method[] members = a.annotationType().getDeclaredMethods();
            Arrays.sort(members, (x, y) -> x.getName().compareTo(y.getName()));
            StringBuilder b = new StringBuilder("@").append(a.annotationType().getName()).append('(');
            for (int i = 0; i < members.length; i++) {
                if (i > 0) {
                    b.append(", ");
                }
                try {
                    b.append(members[i].getName()).append('=').append(canon(members[i].invoke(a)));
                } catch (ReflectiveOperationException e) {
                    b.append(e);
                }
            }
            return b.append(')').toString();
        }
        if (value != null && value.getClass().isArray()) {
            List<String> items = new ArrayList<>();
            for (int i = 0; i < java.lang.reflect.Array.getLength(value); i++) {
                items.add(canon(java.lang.reflect.Array.get(value, i)));
            }
            return items.toString();
        }
        if (value instanceof Class<?>) {
            return ((Class<?>) value).getName();
        }
        return String.valueOf(value);
    }

    static String show(AnnotatedElement e) {
        return show(e.getDeclaredAnnotations());
    }

    static String params(Executable e) {
        StringBuilder b = new StringBuilder();
        for (Annotation[] list : e.getParameterAnnotations()) {
            b.append(show(list));
        }
        return b.toString();
    }

    static String types(AnnotatedType t) {
        String s = show(t.getDeclaredAnnotations());
        if (t instanceof AnnotatedArrayType) {
            s += "[" + types(((AnnotatedArrayType) t).getAnnotatedGenericComponentType()) + "]";
        }
        if (t instanceof AnnotatedParameterizedType) {
            for (AnnotatedType arg : ((AnnotatedParameterizedType) t).getAnnotatedActualTypeArguments()) {
                s += "<" + types(arg) + ">";
            }
        }
        return s;
    }

    public static void main(String[] args) throws Exception {
        Class<Main> c = Main.class;
        System.out.println(show(c));
        System.out.println(show(Child.class.getAnnotations()));
        System.out.println(show(Child.class.getDeclaredAnnotations()));
        System.out.println(show(c.getAnnotationsByType(Tag.class)));
        Field f = c.getField("field");
        System.out.println(show(f) + " " + types(f.getAnnotatedType()));
        System.out.println(show(c.getField("numbers")) + show(c.getField("CONST")));
        System.out.println(types(c.getField("matrix").getAnnotatedType()));
        System.out.println(show(c.getConstructor()) + params(c.getConstructor()));
        Constructor<Main> k = c.getConstructor(int.class, String.class, long.class);
        System.out.println(show(k) + params(k));
        Method m = c.getMethod("method", String.class, int.class);
        System.out.println(show(m) + params(m) + types(m.getAnnotatedReturnType()));
        for (AnnotatedType t : m.getAnnotatedParameterTypes()) {
            System.out.println(types(t));
        }
        System.out.println(show(c.getMethod("toString")));
        System.out.println(params(c.getMethod("varargs", String[].class)));
        Method s = c.getMethod("statics", Map.class);
        System.out.println(show(s) + params(s));
        for (Kind kind : Kind.values()) {
            System.out.println(kind + " " + show(Kind.class.getField(kind.name())));
        }
        Constructor<?> ek = Kind.class.getDeclaredConstructors()[0];
        System.out.println(show(ek));
        for (RecordComponent rc : Point.class.getRecordComponents()) {
            System.out.println(rc.getName() + " " + show(rc) + " " + show(rc.getAccessor())
                + " " + show(Point.class.getDeclaredField(rc.getName())) + " "
                + types(rc.getAnnotatedType()));
        }
        Constructor<?> pc = Point.class.getDeclaredConstructors()[0];
        System.out.println(show(pc) + params(pc));
        for (RecordComponent rc : Pair.class.getRecordComponents()) {
            System.out.println(rc.getName() + " " + show(rc) + " " + show(rc.getAccessor())
                + " " + show(Pair.class.getDeclaredField(rc.getName())));
        }
        Constructor<?> pairc = Pair.class.getDeclaredConstructors()[0];
        System.out.println(show(pairc) + params(pairc));
        Constructor<?> ic = Inner.class.getDeclaredConstructors()[0];
        System.out.println(show(ic) + params(ic));
        List<String> impl = new ArrayList<>();
        for (Method im : Impl.class.getDeclaredMethods()) {
            impl.add(im.getReturnType().getSimpleName() + " " + im.isBridge() + " " + show(im));
        }
        Collections.sort(impl);
        System.out.println(impl);
        System.out.println(show(Generic.class.getMethod("get")));
        Method info = Info.class.getMethod("nesteds");
        System.out.println(canon(info.getDefaultValue()));
        System.out.println(Info.class.getMethod("number").getDefaultValue() + " "
            + Info.class.getMethod("big").getDefaultValue() + " "
            + Info.class.getMethod("color").getDefaultValue() + " "
            + Info.class.getMethod("type").getDefaultValue());
        System.out.println(show(Info.class) + " " + show(Tag.class));
        System.out.println(Info.class.isAnnotation() + " " + Modifier.toString(Info.class.getModifiers())
            + " " + Arrays.toString(Info.class.getInterfaces()));
        Package pkg = Main.class.getPackage();
        System.out.println(show(pkg));
    }
}
