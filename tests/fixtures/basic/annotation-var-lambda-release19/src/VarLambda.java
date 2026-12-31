import java.lang.annotation.ElementType;
import java.lang.annotation.Target;
import java.util.function.Consumer;

class VarLambda {
    void test() {
        Consumer<String> c = (@TA var v) -> {};
    }

    @Target(ElementType.TYPE_USE)
    @interface TA {}
}
