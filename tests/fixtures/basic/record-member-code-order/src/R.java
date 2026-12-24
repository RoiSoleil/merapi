import java.util.function.*;
record R(String t) implements Supplier<String> { public String get() { return t; } }
class Z { static class In {} void m() { record L(In t) implements Supplier<In> { public In get() { return t; } } record K(In t) implements Comparable<K> { public int compareTo(K k) { return 0; } } } record M(int q) implements Supplier<In> { public In get() { return null; } } }
