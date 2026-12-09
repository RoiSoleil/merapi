import java.lang.annotation.*;
@Retention(RetentionPolicy.CLASS) @Target(ElementType.TYPE_USE) @interface TA {}
class P {
    java.util.function.Function<String,String> f = (@TA String s) -> s;
}
