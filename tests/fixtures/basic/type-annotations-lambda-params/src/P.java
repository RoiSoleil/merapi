import java.lang.annotation.*;
@Retention(RetentionPolicy.CLASS) @Target(ElementType.TYPE_USE) @interface TA {}
class P {
    java.util.function.Function<String,String> f = (@TA String s) -> s;
    Object m() {
        java.util.function.Function<String[][],String[][]> g = (String s @TA [] @TA []) -> s;
        return g;
    }
}
