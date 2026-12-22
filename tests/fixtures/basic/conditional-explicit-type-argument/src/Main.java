public class Main {
    @SuppressWarnings("unchecked")
    static <C> C cast(Object o) {
        return (C) o;
    }

    static <C extends Integer> C bounded(C c) {
        return c;
    }

    static class Box<T> {
        T t;

        Box(T t) {
            this.t = t;
        }

        T get() {
            return t;
        }

        <U> U same(U u) {
            return u;
        }
    }

    static class SubBox extends Box<Integer> {
        SubBox() {
            super(1);
        }
    }

    public static void main(String[] args) {
        boolean b = args.length == 0;
        Comparable<?> compared = b ? Main.<Integer>cast(1) : 1.5;
        Object plain = b ? Main.<Integer>cast(1) : 1.5;
        Object parens = b ? (Main.<Integer>cast(1)) : 1.5;
        Object nested = b ? (b ? Main.<Integer>cast(1) : 2) : 1.5;
        Object bound = b ? Main.<Integer>bounded(1) : 1.5;
        Object inherited = b ? new SubBox().<Integer>same(2) : 1.5;
        Object missing = b ? Main.<Integer>cast(null) : 1.5;
        Object member = b ? new Box<Integer>(1).get() : 1.5;
        Object field = b ? new Box<Integer>(1).t : 1.5;
        System.out.println(compared + " " + plain + " " + parens + " " + nested + " " + bound);
        System.out.println(inherited + " " + missing + " " + member + " " + field);
    }
}
