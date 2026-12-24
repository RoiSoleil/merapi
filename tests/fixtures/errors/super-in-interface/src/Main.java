import java.util.function.Supplier;

interface Main {
    default int a() { return super.hashCode(); }
    default Object b() { return super.missing; }
    default void c() { Supplier<Integer> s = super::hashCode; }
    default void d() { Runnable r = () -> super.toString(); }
    static int e() { return super.hashCode(); }
}
