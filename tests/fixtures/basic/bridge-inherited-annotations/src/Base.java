import java.lang.annotation.Retention;
import java.lang.annotation.RetentionPolicy;

abstract class Base<T> {
    @Retention(RetentionPolicy.RUNTIME)
    @interface Check {
        String value() default "base";
    }

    @Retention(RetentionPolicy.RUNTIME)
    @interface Arg {
    }

    @Retention(RetentionPolicy.CLASS)
    @interface Kept {
    }

    @Check
    public void plain() {
    }

    @Check("named")
    @Kept
    @Deprecated
    public String withArg(@Arg String s, int n) {
        return s + n;
    }

    public void unannotated() {
    }

    @Check("generic")
    public T get(T t) {
        return t;
    }
}
