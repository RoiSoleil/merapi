import java.util.List;

interface Crud<T> {
    <S extends T> S save(S s);
}

class WrongBound implements Crud<String> {
    public <S extends Integer> S save(S s) {
        return s;
    }
}

class WrongBoundAnnotated implements Crud<String> {
    @Override
    public <S extends CharSequence> S save(S s) {
        return s;
    }
}

class TextIn {
    <R extends Appendable & CharSequence> CharSequence textTo(R a) {
        return a;
    }
}

class BadReturn extends TextIn {
    @Override
    <T extends Appendable & CharSequence> Integer textTo(T a) {
        return 0;
    }
}

interface Phrases<Y> {
    <T> T with(List<T> m);

    boolean with(Y m);
}

class Base<X> {
    public <T> T with(List<T> m) {
        return m.get(0);
    }
}

class Expectations extends Base<List<Boolean>> implements Phrases<List<Boolean>> {
}

abstract class Concrete {
    void run() {
    }
}

abstract class Reabstract extends Concrete {
    abstract void run();
}

class Leaf extends Reabstract {
}

interface Defaulted {
    default void go() {
    }
}

interface Redeclared extends Defaulted {
    void go();
}

class Impl implements Redeclared {
}
