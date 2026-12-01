import java.lang.foreign.MemorySegment;

class R {
    MemorySegment m(MemorySegment s) {
        return s.reinterpret(8);
    }

    MemorySegment n(MemorySegment s) {
        return s
            .reinterpret(16)
            .reinterpret(4, null, null);
    }

    @SuppressWarnings("restricted")
    MemorySegment quiet(MemorySegment s) {
        return s.reinterpret(8);
    }
}
