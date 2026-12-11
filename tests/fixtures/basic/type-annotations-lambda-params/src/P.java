import java.lang.annotation.*;
@Retention(RetentionPolicy.CLASS) @Target(ElementType.TYPE_USE) @interface TA {}
@Retention(RetentionPolicy.CLASS) @Target(ElementType.TYPE_USE) @interface TB {}
@Retention(RetentionPolicy.CLASS) @Target(ElementType.TYPE_USE) @interface TC {}
class P {
    java.util.function.Function<String,String> f = (@TA String s) -> s;
    Object m() {
        java.util.function.Function<String[][],String[][]> g = (String s @TA [] @TA []) -> s;
        java.util.function.Function<String[][],String[][]> h = (@TA String @TB[] @TC... s) -> s;
        return g;
    }
}
