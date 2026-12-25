import java.util.*; import java.io.Serializable;
class Main<T, N extends Number, C extends Comparable<C>> {
    static class Base { } interface Itf { } static class Sub extends Base implements Itf { } static final class Fin { }
    interface A<R extends Number> { } interface B<R extends Comparable<R>> { } interface D<R extends Base & Itf> { } interface E<X extends Y, Y> { } interface F<S extends F<S>> { } interface H<K extends Enum<K>, L extends Collection<? super K>> { }
    A<? super String> a1; A<? super Object> a2; A<? super Fin> a3; B<? super Object> b1; B<? super Base> b2; D<? super Base> d1; D<? extends Fin> d2; D<? super Itf> d3; E<? super Integer, String> e1; F<? super String> f1; A<? extends Fin> a4; A<? extends String> a5; B<? super Thread> b3; EnumMap<? super String, T> m1; H<Thread.State, ? super String> h1; H<Thread.State, ? extends List<Integer>> h2;
}
