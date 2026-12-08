import java.util.Objects;

interface Gen<T> {
    default T id(T t) {
        return t;
    }
}

abstract class GB {
    abstract String id(String s);
}

abstract class GC extends GB implements Gen<String> {}

interface Str {
    default String id(String t) {
        return t;
    }
}

abstract class GD extends GB implements Str {}

interface ObjI {
    default Object id(String t) {
        return t;
    }
}

abstract class GE extends GB implements ObjI {}

interface Gen2<T> {
    default String id(T t) {
        return null;
    }
}

abstract class GF extends GB implements Gen2<String> {}

abstract class GBG<T> {
    abstract T id(T s);
}

abstract class GG extends GBG<String> implements Str {}

abstract class GH extends GBG<String> implements Gen<String> {}

interface Q<T> {
    default String id(T t) {
        return null;
    }
}

abstract class QB {
    abstract Object id(String s);
}

abstract class QC extends QB implements Q<String> {}

abstract class ZB {
    abstract void m(String s);
}

interface ZI<T> {
    default void m(T s) {}
}

abstract class Z extends ZB implements ZI<String> {
    void t() {
        m("y");
    }
}

public class Main {
    void m(GC gc, GD gd, GE ge, GF gf, GG gg, GH gh, QC qc) {
        gc.id("x");
        gc.id(Objects.requireNonNull("x"));
        gd.id("x");
        ge.id("x").length();
        gf.id("x");
        gg.id("x");
        gh.id("x");
        qc.id("x");
    }
}
