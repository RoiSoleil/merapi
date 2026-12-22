import java.util.List;

class Known {
}

interface Extra {
}

class Base {
    <S extends Known & Extra> Object x(List<S> a) {
        return null;
    }

    <S extends Known> Object w(List<S> a) {
        return null;
    }
}

class Derived extends Base {
    <S extends Missing & Extra> Object x(List<S> a) {
        return null;
    }

    <S extends Missing> Object w(List<S> a) {
        return null;
    }
}
