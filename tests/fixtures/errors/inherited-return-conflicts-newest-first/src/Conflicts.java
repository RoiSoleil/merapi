interface First {
    int f();
    int g();
    int h(String s);
}

interface Second {
    long f();
    long h(String s);
    long g();
}

interface Both extends First, Second {
}

abstract class Reversed implements Second, First {
}

class Bounded<T extends First & Second> {
}
