import java.util.*;
interface Main {
    default String toString() { return ""; }
    default int hashCode() { return 1; }
    default boolean equals(Object o) { return true; }
    default boolean equals(Main o) { return true; }
    default void finalize() { }
    default Object clone() { return null; }
    default void wait(int i) { }
}
interface O2 { default Class<?> getClass() { return null; } }
interface O3 extends Comparator<String> { default boolean equals(Object x) { return false; } }
