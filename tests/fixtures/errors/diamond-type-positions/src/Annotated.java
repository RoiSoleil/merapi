@java.lang.annotation.Target({java.lang.annotation.ElementType.TYPE_USE, java.lang.annotation.ElementType.FIELD})
@interface TA {}

class Annotated {
    @TA Sub.Inner<> f;
}
