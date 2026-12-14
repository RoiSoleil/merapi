package castannoprim;
import java.lang.annotation.ElementType;
import java.lang.annotation.Retention;
import java.lang.annotation.RetentionPolicy;
import java.lang.annotation.Target;

class P {
    @Retention(RetentionPolicy.RUNTIME)
    @Target(ElementType.TYPE_USE)
    @interface A {}

    int f(long someLong, boolean b) {
        if ((@A boolean) b) {
            return (@A int) someLong;
        }
        Runnable r = () -> {
            if ((@A boolean) b) {
                System.out.println((@A int) someLong);
            }
        };
        r.run();
        return (@A int) someLong + 1;
    }
}
