import java.util.*;

public class Main {
    interface I<T> {}
    interface J extends I<String> {}
    interface K extends I<Integer> {}
    static abstract class A implements J, K {}
    static abstract class B implements I<String> {}
    static abstract class C extends B implements K {}
    static abstract class D extends B implements J {}
    static abstract class E<T extends Number & Comparable<String>> {}
    static abstract class F<T extends String & Comparable<Main>> {}
    static abstract class G<T> implements Comparable<List<?>> {}
    static abstract class H extends G<String> implements Comparable<List<?>> {}
    interface L extends J, K {}
    static abstract class M extends ArrayList implements List<String> {}
    static abstract class N extends B implements I {}
    static abstract class O<T> extends AbstractList<T> implements List<T>, Collection<T> {}
    static abstract class P<T extends Comparable<T>> implements Comparable<P<T>> {}
}
