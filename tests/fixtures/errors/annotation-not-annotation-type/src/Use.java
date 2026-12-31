import java.lang.annotation.Annotation;

class Use<Override extends Annotation> {
    @PrimitiveWrap(@PrimitiveImpl)
    int field;

    Use(@Override String foo) {}

    @interface Primitive {
        int value();
    }

    @interface PrimitiveWrap {
        Primitive value();
    }

    interface PrimitiveImpl extends Primitive {
    }
}
