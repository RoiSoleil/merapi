import java.io.*;
import java.util.*;
import java.util.function.*;

class Unchecked extends RuntimeException { }
interface Named { void writeObject(String n, Object o) throws Unchecked; }
interface Plain { void writeObject(Object o) throws Unchecked; Object readObject() throws Unchecked; }
interface Both extends Named, Plain, ObjectOutput, ObjectInput { }
interface Reversed extends ObjectOutput, ObjectInput, Plain, Named { }
class Main {
    void a(Both w, List<Object> l) { l.forEach(w::writeObject); Supplier<Object> s = w::readObject; Function<Both, Object> f = Both::readObject; }
    void b(Reversed w, List<Object> l) { l.forEach(w::writeObject); Supplier<Object> s = w::readObject; }
    <Z extends Plain & ObjectOutput> void c(Z w, List<Object> l) { l.forEach(w::writeObject); }
    void d(Both w, Optional<Object> o) { o.map(x -> 1).ifPresent(w::writeObject); Object r = o.orElseGet(w::readObject); }
    public static void main(String[] args) {
        int[] count = new int[1];
        Plain plain = new Plain() {
            public void writeObject(Object o) { count[0]++; }
            public Object readObject() { return "read"; }
        };
        List.of(1, 2).forEach(plain::writeObject);
        System.out.println(count[0] + " " + Optional.empty().orElseGet(plain::readObject));
    }
}
