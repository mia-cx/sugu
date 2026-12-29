// Throwaway Go reference. Sample the heap with normal GC pacing.
package main

import (
	"encoding/binary"
	"fmt"
	"os"
	"runtime"
	"slices"
	"strconv"
	"time"
)

func report(samples []int64, hash uint64) {
	var m runtime.MemStats
	runtime.ReadMemStats(&m)
	fmt.Println(hash, m.HeapSys-m.HeapReleased, m.HeapInuse, m.HeapAlloc)
	var b [1]byte
	os.Stdin.Read(b[:])
	slices.Sort(samples)
	avg := func(xs []int64) float64 {
		var sum int64
		for _, v := range xs {
			sum += v
		}
		return float64(sum) / float64(len(xs))
	}
	n := len(samples)
	fmt.Printf("%.2f %d %.2f\n", avg(samples), samples[n-1-n/100], avg(samples[n-(n+99)/100:]))
}

const tile = 256 * 256 * 4

type change struct {
	index  int
	before []byte
}

func image(samples []int64) {
	var doc [16][]byte
	var ring [8]change
	for i := range doc {
		doc[i] = make([]byte, tile)
		for j := range doc[i] {
			doc[i][j] = byte(i)
		}
	}
	for i := range samples {
		start := time.Now()
		k := i % len(doc)
		draft := slices.Clone(doc[k])
		draft[(i*17%(tile/4))*4] ^= 255
		old := doc[k]
		doc[k] = draft
		ring[i%len(ring)] = change{k, old}
		samples[i] = time.Since(start).Nanoseconds()
	}
	var hash uint64
	for _, p := range doc {
		for _, v := range p {
			hash += uint64(v)
		}
	}
	for _, c := range ring {
		hash += uint64(c.index)
		for _, v := range c.before {
			hash += uint64(v)
		}
	}
	report(samples, hash)
	runtime.KeepAlive(&doc)
	runtime.KeepAlive(&ring)
}

func fixed(samples []int64) {
	var table [1024]*[96]byte
	for i := range table {
		table[i] = new([96]byte)
	}
	var hash uint64
	for i := range samples {
		start := time.Now()
		k := i * 31 % len(table)
		next := new([96]byte)
		for j := range next {
			next[j] = byte(i)
		}
		old := table[k]
		table[k] = next
		hash += uint64(old[i%96])
		samples[i] = time.Since(start).Nanoseconds()
	}
	for _, p := range table {
		hash += uint64(p[0])
	}
	report(samples, hash)
	runtime.KeepAlive(&table)
}

type document [64]*[2048]byte

func leaf(samples []int64) {
	labels := make([]uint64, 0, len(samples))
	doc := new(document)
	for i := range doc {
		doc[i] = new([2048]byte)
		for j := range doc[i] {
			doc[i][j] = byte(i)
		}
	}
	for i := range samples {
		start := time.Now()
		next := new(document)
		for j, p := range doc {
			next[j] = new(*p)
		}
		k := i % len(doc)
		next[k][0] = byte(i)
		labels = append(labels, binary.NativeEndian.Uint64(doc[k][:8]))
		doc = next
		samples[i] = time.Since(start).Nanoseconds()
	}
	var hash uint64
	for _, v := range labels {
		hash += v
	}
	for _, p := range doc {
		for _, v := range p {
			hash += uint64(v)
		}
	}
	report(samples, hash)
	runtime.KeepAlive(doc)
	runtime.KeepAlive(labels)
}

type symbol [3]uint64

func insert(table []symbol, item symbol) {
	j := int(item[0]*2654435761) % len(table)
	for table[j][0] != 0 {
		j = (j + 1) % len(table)
	}
	table[j] = item
}

func symbols(samples []int64) {
	table := make([]symbol, 16)
	for i := range samples {
		start := time.Now()
		if i == len(table)/2 {
			next := make([]symbol, 2*len(table))
			for _, item := range table {
				if item[0] != 0 {
					insert(next, item)
				}
			}
			table = next
		}
		k := uint64(i)
		insert(table, symbol{k + 1, k * 3, k*3 + 2})
		samples[i] = time.Since(start).Nanoseconds()
	}
	var hash uint64
	for i, v := range table {
		hash += v[0]*uint64(i) + v[1] + v[2]
	}
	report(samples, hash)
	runtime.KeepAlive(table)
}

type expr struct {
	inner      *expr
	start, end uint64
}

func tree(samples []int64) {
	var root *expr
	for i := range samples {
		start := time.Now()
		root = &expr{root, uint64(i), uint64(i + 1)}
		samples[i] = time.Since(start).Nanoseconds()
	}
	var hash uint64
	for p := root; p != nil; p = p.inner {
		hash += p.start + p.end
	}
	report(samples, hash)
	runtime.KeepAlive(root)
}

type element struct {
	left, right *element
	id, style   uint64
}

func build(i, frame uint64) *element {
	if i > 1000 {
		return nil
	}
	return &element{build(i*2, frame), build(i*2+1, frame), i, i ^ frame}
}

func draw(p *element) uint64 {
	if p == nil {
		return 0
	}
	return draw(p.left) + draw(p.right) + p.id*p.style
}

func ui(samples []int64) {
	var hash uint64
	for i := range samples {
		start := time.Now()
		hash += draw(build(1, uint64(i)))
		samples[i] = time.Since(start).Nanoseconds()
	}
	report(samples, hash)
}

func main() {
	n, err := strconv.Atoi(os.Args[2])
	if err != nil {
		panic(err)
	}
	run := map[string]func([]int64){"image": image, "map": fixed, "leaf": leaf, "symbols": symbols, "tree": tree, "ui": ui}
	run[os.Args[1]](make([]int64, n))
}
