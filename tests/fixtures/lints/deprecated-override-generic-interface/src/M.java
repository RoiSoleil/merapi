interface MCS<T> { @Deprecated boolean isLenient(); int q(); }
class CS<T> implements MCS<T> { public boolean isLenient() { return true; } public int q() { return 1; } }
class MSI<T> extends CS<T> implements MCS<T> { }
