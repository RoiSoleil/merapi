interface First {
    <T> void m(T a, String b);

    Object m(String a, Object b);
}

interface Narrower extends First {
    String m(String a, Object b);
}

interface Both extends First, Narrower {
}

abstract class Implementing implements First, Narrower {
}

interface Left {
    Object n(String a, Object b);

    <T> Object n(T a, String b);
}

interface Right {
    String n(String a, Object b);
}

interface Unrelated extends Right, Left {
}

interface Defaults {
    default Object o(Comparable<String> a, String b) {
        return null;
    }
}

interface Overriding extends Defaults {
    default Object o(Comparable<String> a, String b) {
        return null;
    }

    Object o(String a, Object b);
}

class Ambiguous {
    void inherited(Both both, Implementing implementing) {
        both.m("a", "b");
        implementing.m("a", "b");
    }

    void unrelated(Unrelated u) {
        u.n("a", "b");
    }

    <X extends Left & Right> void bounded(X x) {
        x.n("a", "b");
    }

    <X extends Defaults & Overriding> void overridden(X x) {
        x.o("a", "b");
    }
}
