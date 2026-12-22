interface First {
    Comparable<String> name();
}

interface Second {
    java.io.Serializable name();
}

interface Merged extends First, Second {
    String name();
}

interface Base {
    default int value() {
        return 1;
    }
}

interface Overriding extends Base {
    default int value() {
        return 2;
    }
}

interface Abstracting extends Base {
    int value();
}

abstract class Hidden {
    abstract int value();
}

class Concrete implements Base {
    public int value() {
        return 3;
    }
}

interface Other {
    int value();
}

class Main {
    static <T extends First & Second & Merged> String name(T t) {
        return t.name();
    }

    static <T extends Base & Overriding> int overriding(T t) {
        return t.value();
    }

    static <T extends Base & Abstracting> int abstracting(T t) {
        return t.value();
    }

    static <T extends Concrete & Base & Other> int concrete(T t) {
        return t.value();
    }

    static <T extends Hidden & Other> void hidden(T t) {
    }

    static class Leaf extends Concrete implements Other {
    }

    public static void main(String[] args) {
        System.out.println(name((Merged) () -> "merged"));
        System.out.println(overriding(new Overriding() {
        }));
        System.out.println(abstracting(() -> 4));
        System.out.println(concrete(new Leaf()));
        Object o = new Leaf();
        System.out.println(((Concrete & Other) o).value());
        System.out.println(o instanceof Hidden ? ((Hidden & Other) o).toString() : "none");
    }
}
