import java.util.*; import java.util.function.*;
class K19 { static class T {} static <T> void m(T p){ interface I<T> extends Supplier<T> {} record R<T>(T t) implements Supplier<T> { public T get(){ return t; } } } }
