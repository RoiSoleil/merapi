interface Q<T> {
    default String id(T t) {
        return null;
    }
}

interface S {
    default String id(String t) {
        return null;
    }
}

interface A<T> {
    String id(T t);
}

interface R {
    default Object id(String t) {
        return null;
    }
}

class CB {
    String id(String s) {
        return s;
    }
}

class PB {
    public Integer id(String s) {
        return 1;
    }
}

class SB {
    public static String id(String s) {
        return s;
    }
}

abstract class CC extends CB implements Q<String> {}

abstract class CD extends CB implements S {}

abstract class CE extends CB implements A<String> {}

abstract class PC extends PB implements S {}

abstract class PD extends PB implements R {}

abstract class SC extends SB implements S {}

public class Main {}
