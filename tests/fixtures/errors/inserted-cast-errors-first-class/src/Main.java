import java.util.*;
import p.*;

class Main {
    void loop() { for (var x : List.of(Pub.a(), Pub.b())) x.vis(); }
    void lambda() { List.of(Pub.a(), Pub.b()).forEach(x -> x.d()); }

    class Inner {
        void loop() { for (var x : List.of(Pub.a(), Pub.b())) x.vis(); }
        void call() { List.of(Pub.a(), Pub.b()).get(0).vis(); }
    }
}

class Other {
    void call() { List.of(Pub.a(), Pub.b()).get(0).vis(); }
}
