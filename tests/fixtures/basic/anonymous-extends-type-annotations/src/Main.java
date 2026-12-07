import java.lang.annotation.ElementType;
import java.lang.annotation.Retention;
import java.lang.annotation.RetentionPolicy;
import java.lang.annotation.Target;
import java.lang.reflect.AnnotatedParameterizedType;
import java.lang.reflect.AnnotatedType;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;

public class Main {
    @Target(ElementType.TYPE_USE)
    @Retention(RetentionPolicy.RUNTIME)
    @interface TA {
        int value();
    }

    static String show(AnnotatedType type) {
        AnnotatedParameterizedType p = (AnnotatedParameterizedType) type;
        return Arrays.toString(p.getAnnotations()) + ","
                + Arrays.toString(p.getAnnotatedActualTypeArguments()[0].getAnnotations());
    }

    interface I<T> {}

    public static void main(String[] args) {
        Object list = new @TA(3) ArrayList<@TA(4) List<Number>>() {};
        System.out.println(show(list.getClass().getAnnotatedSuperclass()));
        Object iface = new @TA(5) I<@TA(6) String>() {};
        System.out.println(show(iface.getClass().getAnnotatedInterfaces()[0]));
    }
}
