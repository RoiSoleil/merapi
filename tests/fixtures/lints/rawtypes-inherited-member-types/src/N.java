import java.util.*;
class N {
    static class B<T extends Number> { }
    interface I<T extends Number> { }
    Object a = new B<String>() { };
    Object b = new I<String>() { };
    Object c = new B() { };
    Object d = new ArrayList() { };
    Object e = new B();
    Object f = new B<>() { };
    Object g = new ArrayList<List>() { };
}
