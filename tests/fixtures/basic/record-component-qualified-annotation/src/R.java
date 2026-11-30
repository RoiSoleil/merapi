import java.lang.annotation.ElementType;
import java.lang.annotation.Retention;
import java.lang.annotation.RetentionPolicy;
import java.lang.annotation.Target;
import java.lang.reflect.RecordComponent;
import java.util.Arrays;

public record R(@R.Both java.util.Date date, @R.Both R.Kind kind, String plain) {
    enum Kind { A }

    @Retention(RetentionPolicy.RUNTIME)
    @Target({ElementType.METHOD, ElementType.FIELD, ElementType.PARAMETER, ElementType.TYPE_USE})
    @interface Both {
    }

    @Retention(RetentionPolicy.RUNTIME)
    @Target({ElementType.FIELD, ElementType.TYPE_USE})
    @interface FieldOnly {
    }

    public static void main(String[] args) throws Exception {
        for (RecordComponent c : R.class.getRecordComponents()) {
            System.out.println(c.getName() + " " + Arrays.toString(c.getAnnotations())
                    + " " + Arrays.toString(c.getAccessor().getAnnotations())
                    + " " + Arrays.toString(R.class.getDeclaredField(c.getName()).getAnnotations()));
        }
    }
}
