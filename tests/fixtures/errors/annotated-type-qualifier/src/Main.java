import java.lang.annotation.ElementType;
import java.lang.annotation.Target;

class Main {
    @interface A {}

    @Target(ElementType.TYPE_USE)
    @interface T {}

    public static void main(String... args) {
        java.util.@A Arrays.stream(args);
        java.util.@T Arrays.stream(args);
    }
}
