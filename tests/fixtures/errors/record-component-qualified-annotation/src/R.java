import java.lang.annotation.ElementType;
import java.lang.annotation.Target;

public record R(@R.FieldOnly Thread.State state, @R.Both R.Kind kind, @R.TypeOnly java.util.Date date) {
    enum Kind { A }

    @Target({ElementType.METHOD, ElementType.FIELD, ElementType.PARAMETER, ElementType.TYPE_USE})
    @interface Both {
    }

    @Target({ElementType.FIELD, ElementType.TYPE_USE})
    @interface FieldOnly {
    }

    @Target(ElementType.TYPE_USE)
    @interface TypeOnly {
    }
}
