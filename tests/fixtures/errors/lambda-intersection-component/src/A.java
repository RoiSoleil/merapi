import java.io.Serializable;

class LambdaIntersectionComponent {
    @interface Anno {
    }

    @interface Anno2 {
    }

    static Object foo() {
        return null;
    }

    Anno a1 = (Anno & Serializable) () -> null;
    Anno a2 = (Serializable & Anno & Anno2) () -> null;
    Anno a3 = (Anno & Serializable) LambdaIntersectionComponent::foo;

    static void take() {
        takeAnno(() -> null);
        takeAnno(LambdaIntersectionComponent::foo);
    }

    static <T extends Anno & Serializable> void takeAnno(T t) {
    }
}
