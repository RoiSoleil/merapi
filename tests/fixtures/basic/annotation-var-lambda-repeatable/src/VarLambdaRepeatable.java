import java.lang.annotation.ElementType;
import java.lang.annotation.Target;
import java.util.function.Consumer;

class VarLambdaRepeatable {
    void test() {
        Consumer<String> c = (@TU @TU var v) -> {};
    }

    @Target(ElementType.TYPE_USE)
    @interface TU {}
}
