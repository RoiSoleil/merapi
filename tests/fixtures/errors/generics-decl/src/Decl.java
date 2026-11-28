import java.util.List;
import java.util.Map;

class Bounded<T extends Number> {
    T value;
}

class Cyclic<A extends B, B extends A> {
}

class Statics<T> {
    static T shared;

    static void use() {
        T local = null;
    }
}

public class Decl {
    List<String, Integer> two;
    Map<String> one;
    String<Integer> notGeneric;
    List<int> primitive;
    Bounded<String> outOfBounds;
    Bounded<Integer> fine;

    <T> T[] make() {
        return new T[3];
    }

    Object arrays() {
        return new List<String>[2];
    }

    boolean test(Object o) {
        return o instanceof List<String>;
    }
}
