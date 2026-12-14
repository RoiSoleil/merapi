package p;

import java.util.*;

class C {
    void m(List<?> a) {}
    void m(List<? extends Object> a) {}
    void n(Map<? super String, ? extends Object> a) {}
    void n(Map<? super String, ?> a) {}
    <T> void p(List<T> t) {}
    <U> void p(List<U> t) {}
    <T extends Comparable<? extends Object>> void q(T t) {}
    <U extends Comparable<?>> void q(U t) {}
    void r(List<? super Object> a) {}
    void r(List<?> a) {}
}
