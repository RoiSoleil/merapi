import java.io.IOException;
import java.io.Serializable;
import java.lang.annotation.*;
import java.lang.reflect.*;
import java.util.*;

@Retention(RetentionPolicy.RUNTIME)
@Target({ElementType.TYPE_USE, ElementType.TYPE_PARAMETER})
@interface TA {
    String value();
}

@Retention(RetentionPolicy.CLASS)
@Target(ElementType.TYPE_USE)
@interface TB { }

public class Main<@TA("class-tp") T extends @TA("bound") Number & @TA("ibound") Comparable<T>>
        extends @TA("extends") Object implements @TA("impl") Serializable, Comparable<@TA("arg") Main<T>> {

    public Map<@TA("key") String, List<@TA("elem") ? extends @TA("upper") Number>> map;
    public @TA("outer") String @TA("dim0") [] @TA("dim1") [] grid;
    public List<? super @TA("lower") Integer> sink;
    public @TB int prim;
    public Holder.Outer.@TA("inner") Inner nested;
    public Holder.@TA("outer2") Outer.@TA("inner2") Inner nested2;
    public @TA("static") Static staticNested;
    public java.util.@TA("qualified") List<String> qualified;
    public int @TA("decl-dims") [] dims[];


    public static class Static { }

    public <@TA("mtp") U extends @TA("mbound") CharSequence> @TA("ret") List<@TA("retarg") U> method(
            @TA("p0") U first, List<@TA("p1arg") String> second, @TA("va") String @TA("va-dim") ... rest)
            throws @TA("throws") IOException, @TA("throws2") RuntimeException {
        return null;
    }

    public void receiver(@TA("receiver") Main<T> this) { }

    public int compareTo(Main<T> o) {
        return 0;
    }

    public record Rec(@TA("comp") String name, List<@TA("comp-arg") Integer> values,
            @TA("comp-va-elem") String @TA("comp-va-dim")[] @TA("comp-va-ellipsis")... rest) { }

    static String show(AnnotatedType t) {
        StringBuilder b = new StringBuilder();
        for (Annotation a : t.getDeclaredAnnotations()) {
            b.append(((TA) a).value()).append(' ');
        }
        if (t instanceof AnnotatedArrayType) {
            b.append("[").append(show(((AnnotatedArrayType) t).getAnnotatedGenericComponentType())).append("]");
        }
        if (t instanceof AnnotatedParameterizedType) {
            for (AnnotatedType arg : ((AnnotatedParameterizedType) t).getAnnotatedActualTypeArguments()) {
                b.append("<").append(show(arg)).append(">");
            }
        }
        if (t instanceof AnnotatedWildcardType) {
            for (AnnotatedType u : ((AnnotatedWildcardType) t).getAnnotatedUpperBounds()) {
                b.append("extends(").append(show(u)).append(")");
            }
            for (AnnotatedType l : ((AnnotatedWildcardType) t).getAnnotatedLowerBounds()) {
                b.append("super(").append(show(l)).append(")");
            }
        }
        AnnotatedType owner = t.getAnnotatedOwnerType();
        if (owner != null && owner.getDeclaredAnnotations().length > 0) {
            b.append("owner(").append(show(owner)).append(")");
        }
        return b.toString().trim();
    }

    static String show(TypeVariable<?> v) {
        StringBuilder b = new StringBuilder();
        for (Annotation a : v.getDeclaredAnnotations()) {
            b.append(((TA) a).value()).append(' ');
        }
        for (AnnotatedType bound : v.getAnnotatedBounds()) {
            b.append("bound(").append(show(bound)).append(") ");
        }
        return b.toString().trim();
    }

    public static void main(String[] args) throws Exception {
        Class<?> c = Main.class;
        System.out.println(show(c.getTypeParameters()[0]));
        System.out.println(show(c.getAnnotatedSuperclass()));
        for (AnnotatedType i : c.getAnnotatedInterfaces()) {
            System.out.println("interface " + show(i));
        }
        for (String f : new String[] {"map", "grid", "sink", "prim", "nested", "nested2", "staticNested", "qualified", "dims"}) {
            System.out.println(f + ": " + show(c.getField(f).getAnnotatedType()));
        }
        Method m = c.getMethod("method", CharSequence.class, List.class, String[].class);
        System.out.println(show(m.getTypeParameters()[0]));
        System.out.println("return: " + show(m.getAnnotatedReturnType()));
        for (AnnotatedType p : m.getAnnotatedParameterTypes()) {
            System.out.println("param: " + show(p));
        }
        for (AnnotatedType e : m.getAnnotatedExceptionTypes()) {
            System.out.println("throws: " + show(e));
        }
        Method r = c.getMethod("receiver");
        System.out.println("receiver: " + show(r.getAnnotatedReceiverType()));
        for (RecordComponent rc : Rec.class.getRecordComponents()) {
            System.out.println(rc.getName() + ": " + show(rc.getAnnotatedType()) + " / "
                + show(rc.getAccessor().getAnnotatedReturnType()) + " / "
                + show(Rec.class.getDeclaredField(rc.getName()).getAnnotatedType()));
        }
        for (AnnotatedType p : Rec.class.getDeclaredConstructors()[0].getAnnotatedParameterTypes()) {
            System.out.println("canonical: " + show(p));
        }
    }
}

class Holder {
    public class Outer {
        public class Inner { }
    }
}
