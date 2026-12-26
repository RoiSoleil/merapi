import java.util.*; import java.util.function.*;
class X1 { static int len(String s) { return 1; } static <A, B> B ap(Function<? super A, ? extends B> f, A a) { return null; } static <Q> Q id(Q q) { return q; } static <T extends Comparable<T>> T mx(List<? extends T> l) { return null; }
 void m(boolean b, int i) { id(ap(b ? x -> x.length() : X1::len, "a")); id(ap(b ? X1::len : x -> x.length(), "a")).intValue(); new ArrayList<>(List.of(ap(switch (i) { case 1 -> String::length; default -> x -> x.length(); }, "b"))); mx(List.of(ap(b ? X1::len : x -> x.length(), "a"), 2)); Integer z = id(id(ap(b ? x -> x.length() : X1::len, "a"))); String.valueOf(ap(b ? x -> x.length() : X1::len, "a")); }
}
