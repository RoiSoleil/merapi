package java.lang;

import jdk.internal.RequiresIdentity;
import jdk.internal.ValueBased;

@ValueBased
public final class Vbc {
    void lock() {
        synchronized (this) {
        }
    }
}

@jdk.internal.ValueBased
final class Vbc2 {
}

final class Holder<@RequiresIdentity T> {
    <@jdk.internal.RequiresIdentity K> Holder(@RequiresIdentity Object o) {
    }

    Holder() {
    }

    void put(@jdk.internal.RequiresIdentity Object o) {
    }

    <@RequiresIdentity K> void run() {
    }
}

final class Use {
    void m(Vbc v, Vbc2 w, Integer i) {
        synchronized (v) {
        }
        synchronized (w) {
        }
        Holder<Integer> h = new Holder<>();
        h.put(i);
        Holder<Object> g = new <Integer>Holder<Object>(i);
        Runnable r = h::<Integer>run;
        h.<Integer>run();
    }
}
