package anonbridges;

import java.util.*;
abstract class Br<K0, V0> {
    static abstract class With<K0> {
        <V0> Low<K0, V0> t(Comparator<V0> c) {
            return new Low<K0, V0>() {
                @Override public <K extends K0, V extends V0> ArrayList<K> build() { return null; }
            };
        }
    }
    public abstract <K extends K0, V extends V0> Collection<K> build();
    public <K extends K0, V extends V0> Collection<K> build(Map<? extends K, ? extends V> m) { return null; }
    static abstract class Mid<K0, V0> extends Br<K0, V0> {
        @Override public abstract <K extends K0, V extends V0> List<K> build();
        @Override public <K extends K0, V extends V0> List<K> build(Map<? extends K, ? extends V> m) { return null; }
    }
    static abstract class Low<K0, V0> extends Mid<K0, V0> {
        @Override public abstract <K extends K0, V extends V0> ArrayList<K> build();
        @Override public <K extends K0, V extends V0> ArrayList<K> build(Map<? extends K, ? extends V> m) { return null; }
    }
}
