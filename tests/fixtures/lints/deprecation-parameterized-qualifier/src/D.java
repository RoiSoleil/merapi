import java.util.List;
import java.util.function.Consumer;

class D {
    Dep<String>.I<String> f;
    void use() {
        Dep<String>.I<String> g = null;
        List<Dep<String>.I<String>> h = null;
        Consumer<Dep<String>.I<String>> c = (Dep<String>.I<String> x) -> { };
    }
}
