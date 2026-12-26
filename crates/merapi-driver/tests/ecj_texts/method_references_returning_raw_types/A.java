import java.util.Comparator;
import java.util.List;
import java.util.function.IntFunction;
import java.util.function.Supplier;

class A {
    IntFunction<Comparator<String>[]> f = Comparator[]::new;
    Supplier<List<String>> g = A::raw;
    IntFunction<Comparator<String>[]> h = n -> new Comparator[n];

    static List raw() { return null; }
}
