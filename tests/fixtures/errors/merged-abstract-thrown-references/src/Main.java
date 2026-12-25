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
    void e(ObjectOutput w, List<Object> l) { l.forEach(w::writeObject); }
}
