package p;

import java.util.AbstractList;

public abstract class TagCloud<T> extends AbstractList<TagCloud<T>.Entry> {
    public final class Entry {
        public T item;
    }
}
