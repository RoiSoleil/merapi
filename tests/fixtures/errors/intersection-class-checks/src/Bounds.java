interface Provided {
    default int m() {
        return 0;
    }
}

interface Required {
    int m();
}

interface AlsoProvided {
    default int m() {
        return 1;
    }
}

interface Box<T> {
}

interface Strings extends Box<String> {
}

interface Integers extends Box<Integer> {
}

interface Both extends Strings, Box<Integer> {
}

class Twice<T> {
    public void put(T t) {
    }

    public void put(String s) {
    }
}

interface Self<T> {
    int get(T t);

    long get(String s);
}

abstract class Partial {
    abstract int size();
}

interface Sized {
    long size();
}

class AbstractAndDefault<T extends Provided & Required> {
}

interface TwoDefaults<T extends Provided & AlsoProvided> {
    <U extends Object & Required & Provided> void method();
}

record Arguments<T extends Strings & Integers>(int a) {
    <U extends Strings & Integers> Arguments(U u) {
        this(1);
    }

    <U extends Both> void single() {
    }
}

class Concrete<T extends Twice<String> & Required> {
}

class OneBound<T extends Self<String> & Required> {
}

class Superclass<T extends Partial & Sized> {
}

class Casts {
    Object field = (Provided & Required) null;

    Object cast(Object o) {
        Runnable r = () -> System.out.println((Strings & Integers) o);
        return (Twice<String> & Provided) o;
    }
}

class Missing {
    <T extends Unknown & Strings & Box<Integer>> void missing() {
    }
}
