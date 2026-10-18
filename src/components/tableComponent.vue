<script setup lang="ts">
/**
 * 通用表格组件：按 columns 配置渲染表头与列宽，按 data 渲染行数据。
 *
 * - column.width 支持数字（按 px）或字符串（如 "20%"、"120px"）；
 *   未设置宽度的列在 table-layout: fixed 下平分剩余空间
 * - 单元格默认显示 row[column.key]（null/undefined 兜底为空串）；
 *   需要自定义内容时用具名作用域插槽 #cell-<key>="{ row, value, index }"，
 *   例如操作列：columns 里配 { key: "actions", label: "操作", width: 120 }
 * - 数据为空时显示 #empty 插槽（默认"暂无数据"）
 */
export interface TableColumn {
  /** 对应 data 中的字段名 */
  key: string
  /** 表头文字 */
  label: string
  /** 列宽：数字按 px，或字符串如 "20%"；缺省则平分剩余宽度 */
  width?: number | string
  /** 单元格对齐方式，默认 left */
  align?: "left" | "center" | "right"
}

withDefaults(
  defineProps<{
    columns: TableColumn[]
    data: Record<string, unknown>[]
  }>(),
  {},
)

/** 单元格显示值：null/undefined 兜底空串，其余原样 */
function cellValue(row: Record<string, unknown>, key: string): unknown {
  const v = row[key]
  return v == null ? "" : v
}

/** width 数字转 px，字符串原样 */
function colWidth(width?: number | string): string | undefined {
  if (width == null) return undefined
  return typeof width === "number" ? `${width}px` : width
}
</script>

<template>
  <table class="table-component">
    <colgroup>
      <col v-for="col in columns" :key="col.key" :style="{ width: colWidth(col.width) }" />
    </colgroup>
    <thead>
      <tr>
        <th v-for="col in columns" :key="col.key" :style="{ textAlign: col.align ?? 'left' }">
          {{ col.label }}
        </th>
      </tr>
    </thead>
    <tbody>
      <tr v-for="(row, index) in data" :key="index">
        <td v-for="col in columns" :key="col.key" :style="{ textAlign: col.align ?? 'left' }">
          <slot :name="`cell-${col.key}`" :row="row" :value="cellValue(row, col.key)" :index="index">
            {{ cellValue(row, col.key) }}
          </slot>
        </td>
      </tr>
      <tr v-if="data.length === 0">
        <td :colspan="columns.length" class="table-component__empty">
          <slot name="empty">暂无数据</slot>
        </td>
      </tr>
    </tbody>
  </table>
</template>

<style scoped>
.table-component {
  width: 100%;
  table-layout: fixed;
  border-collapse: collapse;
  font-size: 13px;
  color: rgba(255, 255, 255, 0.92);
}

.table-component th {
  padding: 10px 12px;
  font-size: 12px;
  font-weight: 500;
  text-align: left;
  color: rgba(255, 255, 255, 0.45);
  background: rgba(255, 255, 255, 0.04);
}

.table-component td {
  padding: 10px 12px;
  overflow: hidden;
  white-space: nowrap;
  text-overflow: ellipsis;
  border-bottom: 1px solid rgba(255, 255, 255, 0.06);
}

.table-component tbody tr {
  transition: background-color 0.15s;
}

.table-component tbody tr:hover {
  background: rgba(255, 255, 255, 0.04);
}

.table-component__empty {
  padding: 32px 12px;
  text-align: center;
  color: rgba(255, 255, 255, 0.4);
}
</style>
