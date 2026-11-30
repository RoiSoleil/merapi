import java.lang.annotation.Retention;
import java.lang.annotation.RetentionPolicy;

@C.A(Props.PREFIX + ".type")
public class C {
    static final String X = "x";
    private final Props Props = new Props();

    @Retention(RetentionPolicy.RUNTIME)
    @interface A {
        String value();
    }

    @A(X)
    static class Simple {
        private final String X = "field";
    }

    public static void main(String[] args) {
        System.out.println(C.class.getAnnotation(A.class).value());
        System.out.println(Simple.class.getAnnotation(A.class).value());
        System.out.println(new C().Props);
    }
}

class Props {
    static final String PREFIX = "wx";

    @Override
    public String toString() {
        return "props";
    }
}
